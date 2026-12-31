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

## Download

- **GitHub Releases (Direct APK):** Download the latest signed APK from [**Releases**](https://github.com/halildnm/Notava/releases/latest):
  - **`NotavaFOSS-v1.4.0_arm64-v8a.apk`** *(Recommended — ~17 MB, 100% FOSS, zero Google Play Services)*
  - **`NotavaFOSS-v1.4.0.apk`** *(FOSS Universal — all CPU architectures)*
  - **`Notava-v1.4.0_arm64-v8a.apk`** *(Full Edition — adds Google Cast, Wear OS, Google Drive backup & in-app updates)*
- **Obtainium (Auto-Updates from GitHub):** Add `https://github.com/halildnm/Notava` in [Obtainium](https://obtainium.imranr.dev/) and optionally filter APKs with `NotavaFOSS-.*_arm64-v8a\.apk` (for FOSS) or `Notava-v.*_arm64-v8a\.apk` (for Full).
- **F-Droid / IzzyOnDroid:** FOSS flavor & Fastlane metadata are ready (`io.github.halildnm.notava`); submission metadata lives in [docs/fdroid-metadata-template.yml](docs/fdroid-metadata-template.yml).

> **Signing Certificate SHA-256 (GitHub Releases):**  
> `93:75:59:96:E3:11:F7:68:B1:44:1B:31:51:E8:A4:A3:35:A8:42:E7:16:E7:DB:63:A6:B5:60:61:D3:09:2E:25`

---

## Features

### AI Music Intelligence (Privacy-First & On-Demand)
- **Genius-Style Lyric Annotations (Hybrid Genius + AI):** Keyless Genius community notes highlight meaningful lines & couplets in iconic Genius yellow across any synced/unsynced lyrics source; long-press to pause & read (with 1-tap translation & Jump to line), long-press any un-annotated line for on-demand AI meaning, or switch between Genius and your AI provider anytime.
- **Focused AI Song Summaries:** Dedicated **AI** tab in Now Playing plus quick access from every song's `⋮` menu and Song Info dialog — up to 3 compact tags, **Story & Significance**, optional **Lyrical Meaning**, and a 1-line **AI DJ** launch action.
- **Focused Artist Profile Reports:** Borderless inline AI report directly on artist pages — up to 3 tags, **Their Story & What They're About** with up to 3 quick starting points, and **What Sets Them Apart**.
- **Dual Mode (Open Source + Optional Gemini / Ollama / OpenAI-Compatible BYOK):** Works out of the box with YouTube Music, Genius, MusicBrainz, and Wikipedia — or connect your own free Google Gemini API key or local Ollama/OpenRouter/Groq endpoint (stored locally with Android `EncryptedPrefs`, excluded from backups).
- **Persistent On-Device Cache:** Zero background AI polling; generated summaries are cached locally per language.

### Playback, DSP & Library
- **"You might also like" Related Tracks Drawer:** Dedicated Explore icon in the player opens pure YouTube Music related tracks in 4-row snap-scrolling columns right beneath playback controls (and in landscape's side pane), with instant radio playback, 1-tap Play Next, local-file YouTube matching, and session LRU caching.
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
