<div align="center">

<br/>

<img src="Logo.png" alt="Notava app icon" width="160" />

# Notava

### Open-Source AI Music Player for Android

[![License: GPLv3](https://img.shields.io/badge/License-GPLv3-97C6FD?style=for-the-badge&labelColor=161A26)](LICENSE)
[![Latest release](https://img.shields.io/github/v/release/halildnm/Notava?style=for-the-badge&color=97C6FD&labelColor=161A26)](https://github.com/halildnm/Notava/releases)
[![F-Droid Ready](https://img.shields.io/badge/F--Droid-FOSS%20Flavor%20Ready-97C6FD?style=for-the-badge&labelColor=161A26)](docs/PUBLISHING_FDROID.md)

<br/>

<img src="Banner.png" alt="Notava banner" width="100%" />

</div>

> [!IMPORTANT]
> Notava is a free and open-source (GPL-3.0-only) music player based on [BitChord](https://github.com/kushagrasinghx/BitChord). It is not affiliated with, endorsed by, or connected to YouTube or Google.

---

## Features

### AI Music Intelligence (Privacy-First & On-Demand)
- **AI Song Summaries:** Dedicated **AI** tab in Now Playing plus quick access from every song's `⋮` menu and Song Info dialog — primary genre, subgenres, era, mood tags, story, musical/cultural significance, production analysis, and lyrical themes.
- **Artist Profile Reports:** Inline AI career overview, musical signature, influence, and milestones directly on artist pages.
- **Dual Mode (Open Source + Optional Gemini BYOK):** Works out of the box with YouTube Music, MusicBrainz, and Wikipedia data — or connect your own free Google Gemini API key (stored locally with Android `EncryptedPrefs`, excluded from backups, automatic failover across Gemini 3.5 Flash-Lite / Helium / 3.8 Flash / 3.6 Flash).
- **Persistent On-Device Cache:** Zero background AI polling; generated summaries are cached locally per language.

### Playback, DSP & Library
- **YouTube Music streaming** + **local audio library** (MP3, FLAC, Opus, OGG, WAV, M4A) with gapless playback and true crossfade.
- **On-device DSP analysis:** Real-time BPM & musical key estimation plus multi-band equalizer.
- **Synchronized lyrics & translation:** Word-by-word lyrics animations and on-demand translation.
- **Offline downloads** saved to `Music/Notava` with embedded cover art and Vorbis/ID3 tags.
- **SMB & WebDAV** network library support, Android Auto, home screen widgets, and Listen Together rooms.

---

## Distribution Flavors

| Flavor | Target | Package ID | GMS / Blobs / Self-Updater |
| --- | --- | --- | --- |
| **`fossProd`** | **F-Droid / IzzyOnDroid** | `io.github.halildnm.notava` | None — 100% FOSS, zero GMS, zero prebuilt `.so`/`.aar`, zero Apple fonts/icons, no `REQUEST_INSTALL_PACKAGES` |
| **`fullProd`** | **GitHub Releases** | `io.github.halildnm.notava` | Adds Google Cast, Wear OS companion, Google Drive backup, FFmpeg extra codecs, and in-app OTA updates |

---

## Building from Source

```bash
# Pure FOSS build (identical to F-Droid build servers — requires zero secrets)
./gradlew :app:testFossDevDebugUnitTest :app:assembleFossProdRelease

# Full build (GitHub Releases)
./gradlew :app:testFullDevDebugUnitTest :app:assembleFullProdRelease
```

See [docs/PUBLISHING_FDROID.md](docs/PUBLISHING_FDROID.md) and [docs/fdroid-metadata-template.yml](docs/fdroid-metadata-template.yml) for F-Droid and IzzyOnDroid submission details.

---

## Credits & License

Notava is licensed under the **GNU General Public License v3.0 ([LICENSE](LICENSE))**.  
Built upon [BitChord](https://github.com/kushagrasinghx/BitChord) (GPL-3.0) with full upstream attribution and gratitude to all open-source contributors.
