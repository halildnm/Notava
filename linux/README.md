# Notava Linux

Native Linux music player for [Notava](https://github.com/halildnm/Notava), built from scratch in **Rust + GTK4 / Libadwaita + libmpv**.

## Phase 1 (`linux-v1.0.0-alpha.1`) Features
- **Direct YouTube Music browsing & search** via native Rust InnerTube (`WEB_REMIX`)
- **Gapless audio playback** via `libmpv` (PipeWire / PulseAudio / ALSA) + `yt-dlp` stream resolver with 2-hour TTL cache
- **Full-screen blurred-artwork player** with synced lyrics (`BetterLyrics`, `LyricsPlus`, `LRCLIB`, `YouTube Music`), editable queue, and YouTube Music's pure **"You might also like" / "Bunları da beğenebilirsin"** 4-row horizontal column drawer
- **Compact Mini Player window** (`Ctrl+M`)
- **Linux desktop integration:** MPRIS2 (`org.mpris.MediaPlayer2`), system tray minimize-on-close (`StatusNotifierItem`), automatic **Turkish / English** localization, and full keyboard shortcuts

## Installation

### Fedora (RPM)
`mpv-libs` is packaged in RPM Fusion Free on Fedora:
```bash
sudo dnf install -y https://mirrors.rpmfusion.org/free/fedora/rpmfusion-free-release-$(rpm -E %fedora).noarch.rpm
sudo dnf install ./notava-linux-1.0.0~alpha.1.1-1.fc*.x86_64.rpm
```

### Arch Linux (PKGBUILD)
Download `PKGBUILD` from the release page and run:
```bash
makepkg -si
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
