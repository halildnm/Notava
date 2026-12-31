package com.music.bitchord.data

import com.music.bitchord.data.innertube.InnertubeParser
import com.music.bitchord.data.model.Song
import kotlinx.coroutines.runBlocking
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.jsonObject
import java.io.IOException
import kotlin.test.AfterTest
import kotlin.test.BeforeTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertNull

class RelatedTracksTest {

    @BeforeTest
    fun setUp() {
        YtMusicRepository.clearRelatedCacheForTest()
    }

    @AfterTest
    fun tearDown() {
        YtMusicRepository.clearRelatedCacheForTest()
    }

    private fun json(text: String): JsonObject = Json.parseToJsonElement(text).jsonObject

    private fun responsiveTrack(videoId: String, title: String, artist: String): String = """
        {
          "musicResponsiveListItemRenderer": {
            "playlistItemData": { "videoId": "$videoId" },
            "thumbnail": {
              "musicThumbnailRenderer": {
                "thumbnail": {
                  "thumbnails": [
                    { "url": "https://lh3.googleusercontent.com/$videoId=w226-h226", "width": 226, "height": 226 }
                  ]
                }
              }
            },
            "flexColumns": [
              { "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [ { "text": "$title" } ] } } },
              { "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [ { "text": "$artist" } ] } } }
            ]
          }
        }
    """.trimIndent()

    private fun watchPanelTrack(videoId: String, title: String, artist: String): String = """
        {
          "playlistPanelVideoRenderer": {
            "videoId": "$videoId",
            "title": { "runs": [ { "text": "$title" } ] },
            "longBylineText": { "runs": [ { "text": "$artist • Album • 2024" } ] },
            "navigationEndpoint": {
              "watchEndpoint": {
                "videoId": "$videoId",
                "watchEndpointMusicSupportedConfigs": {
                  "watchEndpointMusicConfig": { "musicVideoType": "MUSIC_VIDEO_TYPE_ATV" }
                }
              }
            }
          }
        }
    """.trimIndent()

    private fun nextResponseJson(
        relatedBrowseId: String? = "MPTRt_seed1234567",
        relatedParams: String? = "ggM%3D",
        watchTracks: List<Triple<String, String, String>> = emptyList(),
    ): JsonObject {
        val relatedTab = if (relatedBrowseId != null) {
            val paramsField = relatedParams?.let { ", \"params\": \"$it\"" }.orEmpty()
            """
            , {
              "tabRenderer": {
                "title": "İlgili",
                "endpoint": {
                  "browseEndpoint": {
                    "browseId": "$relatedBrowseId"$paramsField,
                    "browseEndpointContextSupportedConfigs": {
                      "browseEndpointContextMusicConfig": {
                        "pageType": "MUSIC_PAGE_TYPE_TRACK_RELATED"
                      }
                    }
                  }
                }
              }
            }
            """.trimIndent()
        } else {
            ""
        }
        val queueItems = watchTracks.joinToString(",") { (id, title, artist) ->
            watchPanelTrack(id, title, artist)
        }
        return json(
            """
            {
              "contents": {
                "singleColumnMusicWatchNextResultsRenderer": {
                  "tabbedRenderer": {
                    "watchNextTabbedResultsRenderer": {
                      "tabs": [
                        {
                          "tabRenderer": {
                            "title": "Sıradaki",
                            "content": {
                              "musicQueueRenderer": {
                                "content": {
                                  "playlistPanelRenderer": {
                                    "contents": [ $queueItems ]
                                  }
                                }
                              }
                            }
                          }
                        },
                        {
                          "tabRenderer": {
                            "title": "Şarkı Sözleri",
                            "endpoint": {
                              "browseEndpoint": {
                                "browseId": "MPLYt_lyrics12345",
                                "browseEndpointContextSupportedConfigs": {
                                  "browseEndpointContextMusicConfig": {
                                    "pageType": "MUSIC_PAGE_TYPE_TRACK_LYRICS"
                                  }
                                }
                              }
                            }
                          }
                        }$relatedTab
                      ]
                    }
                  }
                }
              }
            }
            """.trimIndent(),
        )
    }

    @Test
    fun parseRelatedEndpointFindsLocalizedMptrtTabAndSkipsLyrics() {
        val next = nextResponseJson(
            relatedBrowseId = "MPTRt_abc123",
            relatedParams = "wAEB",
        )
        assertEquals("MPTRt_abc123" to "wAEB", InnertubeParser.parseRelatedEndpoint(next))

        val noRelated = nextResponseJson(relatedBrowseId = null)
        assertNull(InnertubeParser.parseRelatedEndpoint(noRelated))
    }

    @Test
    fun parseRelatedSongsExtractsPrimaryTrackShelfVerbatimAndIgnoresLaterShelves() {
        val directShape = json(
            """
            {
              "contents": {
                "sectionListRenderer": {
                  "contents": [
                    {
                      "musicCarouselShelfRenderer": {
                        "contents": [
                          {
                            "musicTwoRowItemRenderer": {
                              "title": { "runs": [ { "text": "Some Album" } ] },
                              "subtitle": { "runs": [ { "text": "Album • Artist" } ] },
                              "navigationEndpoint": { "browseEndpoint": { "browseId": "MPREb_123" } }
                            }
                          }
                        ]
                      }
                    },
                    {
                      "musicCarouselShelfRenderer": {
                        "contents": [
                          ${responsiveTrack("vid00000001", "First Pick", "Artist A")},
                          ${responsiveTrack("vid00000002", "Second Pick", "Artist B")},
                          ${responsiveTrack("vid00000003", "Third Pick", "Artist C")}
                        ]
                      }
                    },
                    {
                      "musicCarouselShelfRenderer": {
                        "contents": [
                          ${responsiveTrack("vid99999999", "Later Shelf Track", "Other Artist")}
                        ]
                      }
                    }
                  ]
                }
              }
            }
            """.trimIndent(),
        )

        val directSongs = InnertubeParser.parseRelatedSongs(directShape)
        assertEquals(listOf("vid00000001", "vid00000002", "vid00000003"), directSongs.map { it.videoId })
        assertEquals(listOf("First Pick", "Second Pick", "Third Pick"), directSongs.map { it.title })

        val tabbedShape = json(
            """
            {
              "contents": {
                "singleColumnBrowseResultsRenderer": {
                  "tabs": [
                    {
                      "tabRenderer": {
                        "content": {
                          "sectionListRenderer": {
                            "contents": [
                              {
                                "musicShelfRenderer": {
                                  "contents": [
                                    ${responsiveTrack("tab00000001", "Tabbed One", "Artist X")},
                                    ${responsiveTrack("tab00000002", "Tabbed Two", "Artist Y")}
                                  ]
                                }
                              }
                            ]
                          }
                        }
                      }
                    }
                  ]
                }
              }
            }
            """.trimIndent(),
        )
        val tabbedSongs = InnertubeParser.parseRelatedSongs(tabbedShape)
        assertEquals(listOf("tab00000001", "tab00000002"), tabbedSongs.map { it.videoId })
    }

    @Test
    fun relatedTracksReturnsPureMptrtOrderAndServesFromLruCache() = runBlocking {
        val seed = Song(videoId = "seed0000001", title = "Seed Song", artist = "Seed Artist", thumbnailUrl = null)
        var nextCalls = 0
        var browseCalls = 0

        val browseJson = json(
            """
            {
              "contents": {
                "sectionListRenderer": {
                  "contents": [
                    {
                      "musicCarouselShelfRenderer": {
                        "contents": [
                          ${responsiveTrack("seed0000001", "Seed Song", "Seed Artist")},
                          ${responsiveTrack("rel00000002", "Track Two", "Artist Two")},
                          ${responsiveTrack("rel00000001", "Track One", "Artist One")}
                        ]
                      }
                    }
                  ]
                }
              }
            }
            """.trimIndent(),
        )

        val first = YtMusicRepository.relatedTracksWith(
            song = seed,
            cookieSnapshot = { "SESSION=A" },
            searchYouTubeVideoId = { error("Should not search for valid YouTube videoId") },
            fetchNext = {
                nextCalls++
                nextResponseJson(relatedBrowseId = "MPTRt_seed1")
            },
            fetchBrowse = { browseId, params ->
                browseCalls++
                assertEquals("MPTRt_seed1", browseId)
                assertEquals("ggM%3D", params)
                browseJson
            },
        )

        assertEquals(listOf("rel00000002", "rel00000001"), first.map { it.videoId })
        assertEquals(1, nextCalls)
        assertEquals(1, browseCalls)

        // Second call with same cookie hits in-memory cache with zero extra network calls.
        val cached = YtMusicRepository.relatedTracksWith(
            song = seed,
            cookieSnapshot = { "SESSION=A" },
            searchYouTubeVideoId = { error("Cache hit must not search") },
            fetchNext = { error("Cache hit must not call next") },
            fetchBrowse = { _, _ -> error("Cache hit must not call browse") },
        )
        assertEquals(first, cached)

        // Cookie change (sign-in/out) invalidates the cached entry and re-fetches.
        val afterSignIn = YtMusicRepository.relatedTracksWith(
            song = seed,
            cookieSnapshot = { "SESSION=B" },
            searchYouTubeVideoId = { error("Should not search") },
            fetchNext = {
                nextCalls++
                nextResponseJson(relatedBrowseId = "MPTRt_seed1")
            },
            fetchBrowse = { _, _ ->
                browseCalls++
                browseJson
            },
        )
        assertEquals(listOf("rel00000002", "rel00000001"), afterSignIn.map { it.videoId })
        assertEquals(2, nextCalls)
        assertEquals(2, browseCalls)
    }

    @Test
    fun relatedTracksFallsBackToRdamvmWatchQueueWhenRelatedTabMissingOrFails() = runBlocking {
        val seed = Song(videoId = "seed0000002", title = "Fallback Seed", artist = "Artist", thumbnailUrl = null)
        val nextWithQueue = nextResponseJson(
            relatedBrowseId = "MPTRt_broken",
            watchTracks = listOf(
                Triple("seed0000002", "Fallback Seed", "Artist"),
                Triple("rdamvm00001", "Radio Track 1", "Band 1"),
                Triple("rdamvm00002", "Radio Track 2", "Band 2"),
            ),
        )

        val songs = YtMusicRepository.relatedTracksWith(
            song = seed,
            cookieSnapshot = { null },
            searchYouTubeVideoId = { null },
            fetchNext = { nextWithQueue },
            fetchBrowse = { _, _ -> throw IOException("temporary browse error") },
        )
        assertEquals(listOf("rdamvm00001", "rdamvm00002"), songs.map { it.videoId })
    }

    @Test
    fun relatedTracksResolvesLocalFilesViaYouTubeSearchAndDoesNotCacheErrors() = runBlocking {
        val local = Song(
            videoId = "local:42",
            title = "Midnight City",
            artist = "M83",
            thumbnailUrl = null,
            localUri = "content://media/external/audio/media/42",
        )
        var searchQueries = mutableListOf<String>()
        var attempts = 0

        // First call fails on network; error must not be cached.
        assertFailsWith<IOException> {
            YtMusicRepository.relatedTracksWith(
                song = local,
                cookieSnapshot = { null },
                searchYouTubeVideoId = { query ->
                    searchQueries += query
                    "dX3k_QDnzHE"
                },
                fetchNext = {
                    attempts++
                    throw IOException("offline")
                },
                fetchBrowse = { _, _ -> error("should not reach browse") },
            )
        }
        assertEquals(listOf("M83 Midnight City"), searchQueries)
        assertEquals(1, attempts)

        // Retry succeeds cleanly and caches under local key.
        val resolved = YtMusicRepository.relatedTracksWith(
            song = local,
            cookieSnapshot = { null },
            searchYouTubeVideoId = { query ->
                searchQueries += query
                "dX3k_QDnzHE"
            },
            fetchNext = { vid ->
                attempts++
                assertEquals("dX3k_QDnzHE", vid)
                nextResponseJson(relatedBrowseId = "MPTRt_m83")
            },
            fetchBrowse = { _, _ ->
                json(
                    """
                    {
                      "contents": {
                        "sectionListRenderer": {
                          "contents": [
                            {
                              "musicCarouselShelfRenderer": {
                                "contents": [
                                  ${responsiveTrack("rel_m83_001", "Wait", "M83")}
                                ]
                              }
                            }
                          ]
                        }
                      }
                    }
                    """.trimIndent(),
                )
            },
        )
        assertEquals(listOf("rel_m83_001"), resolved.map { it.videoId })
        assertEquals(2, attempts)
    }
}
