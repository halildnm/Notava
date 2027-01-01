# Notava Linux

Native Linux music player for [Notava](https://github.com/halildnm/Notava), built from scratch in **Rust + GTK4 / Libadwaita + libmpv**.

## Features (`linux-v1.0.0-alpha.1.2`)
- **Direct YouTube Music browsing & search** via native Rust InnerTube (`WEB_REMIX`)
- **Resilient gapless audio playback** via `libmpv` (PipeWire / PulseAudio / ALSA) with multi-client `yt-dlp --dump-single-json`, live stream probing, local HTTP/1.1 loopback relay (preserving HTTP headers & IPv4 affinity), native InnerTube fallback, and automatic retry
- **Built-in in-app updater** with SHA-256 verification and one-click in-place upgrades via `pkexec` (`dnf upgrade` / `pacman -U` / `apt-get install`) — no need to uninstall previous versions
- **Full-screen blurred-artwork player** with synced lyrics (`BetterLyrics`, `LyricsPlus`, `LRCLIB`, `YouTube Music`), editable queue, and YouTube Music's pure **"You might also like" / "Bunları da beğenebilirsin"** 4-row horizontal column drawer
- **Compact Mini Player window** (`Ctrl+M`)
- **Linux desktop integration:** MPRIS2 (`org.mpris.MediaPlayer2`), system tray minimize-on-close (`StatusNotifierItem`), automatic **Turkish / English** localization, and full keyboard shortcuts

## Installation & In-Place Upgrade

### Fedora / openSUSE (RPM)
`mpv-libs` is packaged in RPM Fusion Free on Fedora:
```bash
# First-time setup (skip if RPM Fusion Free is already enabled)
sudo dnf install -y https://mirrors.rpmfusion.org/free/fedora/rpmfusion-free-release-$(rpm -E %fedora).noarch.rpm

# Install
sudo dnf install -y --setopt=localpkg_gpgcheck=0 ./notava-linux-1.0.0.alpha.1.2-1.fc*.x86_64.rpm

# Upgrade in place (no uninstall needed)
sudo dnf upgrade -y --setopt=localpkg_gpgcheck=0 ./notava-linux-1.0.0.alpha.1.2-1.fc*.x86_64.rpm
```

### Arch Linux (Pre-built package or PKGBUILD)
```bash
# Fast in-place install / upgrade (no compilation)
sudo pacman -U ./notava-linux-1.0.0alpha1.2-1-x86_64.pkg.tar.zst

# Or build from PKGBUILD
makepkg -si
```

### Ubuntu / Debian (DEB)
```bash
# Install / upgrade in place
sudo apt install -y ./notava-linux_1.0.0.alpha.1.2-1_amd64.deb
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
