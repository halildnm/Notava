# Notava Linux

Native Linux music player for [Notava](https://github.com/halildnm/Notava), built from scratch in **Rust + GTK4 / Libadwaita + libmpv**.

## Features (`linux-v1.0.0-alpha.2.1`)
- **Apple Music–inspired design matching Notava mobile:** pure `#000000` / `#FFFFFF` surfaces, `#FA2D48` accent, frosted floating player dock, animated 4-blob artwork mesh gradient, word-by-word karaoke lyrics, and Cairo-rendered `.symbolic.png` icons
- **1-click Google browser sign-in & phone sync:** opens Google's official YouTube Music sign-in in your default browser and automatically captures the session cookie once signed in (supports Firefox/Zen/LibreWolf/Chrome/Chromium/Brave/Vivaldi/Edge incl. Flatpak & Snap, plus manual browser import and Cookie/cURL fallback), alongside portable **Notava Backup JSON** export/import
- **Full Library (7 tabs) & Discovery:** Liked, Playlists, Albums, Artists, Offline Downloads (`~/Music/Notava`), Local Music scanner (`lofty`), History, Explore & Moods/Genres, and **"You might also like"** drawer
- **Dual-mode Equalizer & Audio Controls:** Dynamic 2D tone pad + Manual 7-band EQ with presets, stereo balance, loudness normalization, playback speed, and sleep timer
- **AI Studio & Genius Highlights:** Free Wikipedia/MusicBrainz grounding plus optional Ollama / Gemini / OpenAI BYOK providers, and interactive Genius lyric annotations
- **Social & Scrobbling:** **Listen Together** rooms (shared backend protocol), ListenBrainz scrobbling, Discord Rich Presence, MPRIS2 controls, Compact Mini Player (`Ctrl+M`), system tray, desktop notifications, and full **Turkish / English** localization
- **Resilient playback & in-app updater:** multi-client `yt-dlp --dump-single-json`, loopback HTTP/1.1 relay, native InnerTube fallback, automatic retry, and SHA-256 verified `pkexec` in-place upgrades

## Installation & In-Place Upgrade

### Fedora / openSUSE (RPM)
`mpv-libs` is packaged in RPM Fusion Free on Fedora:
```bash
# First-time setup (skip if RPM Fusion Free is already enabled)
sudo dnf install -y https://mirrors.rpmfusion.org/free/fedora/rpmfusion-free-release-$(rpm -E %fedora).noarch.rpm

# Install
sudo dnf install -y --setopt=localpkg_gpgcheck=0 ./notava-linux-1.0.0.alpha.2.1-1.fc*.x86_64.rpm

# Upgrade in place (no uninstall needed)
sudo dnf upgrade -y --setopt=localpkg_gpgcheck=0 ./notava-linux-1.0.0.alpha.2.1-1.fc*.x86_64.rpm
```

### Arch Linux (Pre-built package or PKGBUILD)
```bash
# Fast in-place install / upgrade (no compilation)
sudo pacman -U ./notava-linux-1.0.0alpha2.1-1-x86_64.pkg.tar.zst

# Or build from PKGBUILD
makepkg -si
```

### Ubuntu / Debian (DEB)
```bash
# Install / upgrade in place
sudo apt install -y ./notava-linux_1.0.0.alpha.2.1-1_amd64.deb
```

### Build from Source
```bash
# Ubuntu / Debian
sudo apt install libgtk-4-dev libadwaita-1-dev libmpv-dev libsqlite3-dev libdbus-1-dev pkg-config yt-dlp

cd linux
cargo build --release -p notava-linux
./target/release/notava
```

## Keyboard Shortcuts
| Shortcut | Action |
| --- | --- |
| `Space` | Play / Pause |
| `Ctrl+F` | Focus Search |
| `Ctrl+L` | Open Lyrics panel |
| `Ctrl+R` | Open "You might also like" panel |
| `Ctrl+M` | Toggle Compact Mini Player window |
| `←` / `→` | Seek ±5 seconds |
| `Shift+←` / `Shift+→` | Previous / Next track |
| `↑` / `↓` | Volume ±5% |
| `Esc` | Close full-screen player |

## Wayland Window Rule (Hyprland) for Always-on-Top Mini Player
```ini
windowrulev2 = float, pin, class:^(io.github.halildnm.Notava)$, title:^(Notava Mini)$
```
