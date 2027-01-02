%global _lto_cflags %{nil}

Name:           notava-linux
Version:        1.0.0~alpha.2.1
Release:        1%{?dist}
Summary:        Native GTK4/Libadwaita YouTube Music player with libmpv and synced lyrics

License:        GPL-3.0-only
URL:            https://github.com/halildnm/Notava
Source0:        https://github.com/halildnm/Notava/archive/refs/tags/linux-v1.0.0-alpha.2.1.tar.gz

BuildRequires:  cargo
BuildRequires:  rust >= 1.92
BuildRequires:  gcc
BuildRequires:  pkgconfig(gtk4) >= 4.14
BuildRequires:  pkgconfig(libadwaita-1) >= 1.5
BuildRequires:  pkgconfig(mpv)
BuildRequires:  pkgconfig(sqlite3)
BuildRequires:  desktop-file-utils

Requires:       gtk4
Requires:       libadwaita
Requires:       mpv-libs
Requires:       sqlite-libs
Requires:       yt-dlp
Requires:       hicolor-icon-theme
Requires:       adwaita-icon-theme
Recommends:     polkit
Suggests:       nodejs

%description
Notava is a fast, native open-source music player for Linux built with Rust,
GTK4, Libadwaita, and libmpv. Features Apple Music–inspired dark/light themes
with animated mesh gradients, 1-click Google browser sign-in & phone sync,
Listen Together rooms, Library, Explore, Local Music, Offline Downloads,
7-band & Dynamic 2D Equalizer, Replay stats, AI DJ & Genius lyric annotations,
synchronized karaoke lyrics, MPRIS2, system tray, in-app updates, and TR/EN.

%prep
%autosetup -n Notava-linux-v1.0.0-alpha.2.1

%build
cd linux
cargo build --release --locked -p notava-linux || cargo build --release -p notava-linux

%install
install -Dm755 linux/target/release/notava %{buildroot}%{_bindir}/notava
install -Dm644 linux/data/io.github.halildnm.Notava.desktop %{buildroot}%{_datadir}/applications/io.github.halildnm.Notava.desktop
install -Dm644 linux/data/io.github.halildnm.Notava.metainfo.xml %{buildroot}%{_datadir}/metainfo/io.github.halildnm.Notava.metainfo.xml
install -Dm644 linux/data/icons/hicolor/scalable/apps/io.github.halildnm.Notava.svg %{buildroot}%{_datadir}/icons/hicolor/scalable/apps/io.github.halildnm.Notava.svg
install -Dm644 linux/data/icons/hicolor/symbolic/apps/io.github.halildnm.Notava-symbolic.svg %{buildroot}%{_datadir}/icons/hicolor/symbolic/apps/io.github.halildnm.Notava-symbolic.svg
desktop-file-validate %{buildroot}%{_datadir}/applications/io.github.halildnm.Notava.desktop

%files
%license LICENSE
%doc linux/README.md
%{_bindir}/notava
%{_datadir}/applications/io.github.halildnm.Notava.desktop
%{_datadir}/metainfo/io.github.halildnm.Notava.metainfo.xml
%{_datadir}/icons/hicolor/scalable/apps/io.github.halildnm.Notava.svg
%{_datadir}/icons/hicolor/symbolic/apps/io.github.halildnm.Notava-symbolic.svg

%changelog
* Sat Jan 02 2027 halildnm <https://github.com/halildnm/Notava> - 1.0.0~alpha.2.1-1
- Add 1-click "Sign in with Google" browser flow with automatic cookie detection, default browser ordering, Flatpak/Snap profile support, and inline waiting bar

* Fri Jan 01 2027 halildnm <https://github.com/halildnm/Notava> - 1.0.0~alpha.2-1
- Full Phase 2 & Phase 3 mobile parity: YouTube sign-in, Library, Explore, Local Music, Offline Downloads, Dynamic/7-Band Equalizer, Replay, AI DJ & Genius lyric annotations, Listen Together phone sync, Discord RPC & ListenBrainz
- Apple Music–inspired dark/light theme, animated 4-blob artwork mesh gradient, embedded SVG icon pack, floating frosted player dock, and karaoke lyrics
- Resolves all Critical/High/Medium/Low blind QA audit issues (deterministic shuffle, safe RestartApp, mandatory SHA-256 updater, unescaped & markup, MPRIS2 Properties.Set, HANDLES_OPEN, Mini Player dragging)

* Fri Jan 01 2027 halildnm <https://github.com/halildnm/Notava> - 1.0.0~alpha.1.2-1
- Fix stream "loading failed" errors and add built-in in-app Linux update checker

* Fri Jan 01 2027 halildnm <https://github.com/halildnm/Notava> - 1.0.0~alpha.1.1-1
- Hotfix: force LC_NUMERIC=C before initializing libmpv on comma-decimal locales

* Fri Jan 01 2027 halildnm <https://github.com/halildnm/Notava> - 1.0.0~alpha.1-1
- Initial Phase 1 Linux alpha release (GTK4/Libadwaita + libmpv + InnerTube + MPRIS2 + Tray)
