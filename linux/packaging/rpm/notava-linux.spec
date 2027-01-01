%global _lto_cflags %{nil}

Name:           notava-linux
Version:        1.0.0~alpha.1.2
Release:        1%{?dist}
Summary:        Native GTK4/Libadwaita YouTube Music player with libmpv and synced lyrics

License:        GPL-3.0-only
URL:            https://github.com/halildnm/Notava
Source0:        https://github.com/halildnm/Notava/archive/refs/tags/linux-v1.0.0-alpha.1.2.tar.gz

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
Suggests:       nodejs

%description
Notava is a fast, native open-source music player for Linux built with Rust,
GTK4, Libadwaita, and libmpv. It features direct YouTube Music browsing via
InnerTube, gapless playback via PipeWire/PulseAudio, synchronized lyrics,
YouTube Music's pure "You might also like" discovery drawer, a compact Mini
Player window, MPRIS2 media controls, system tray support, in-app updates, and
TR/EN locales.

%prep
%autosetup -n Notava-linux-v1.0.0-alpha.1.2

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
* Fri Jan 01 2027 halildnm <https://github.com/halildnm/Notava> - 1.0.0~alpha.1.2-1
- Fix stream "loading failed" errors with multi-client yt-dlp --dump-single-json, live probing, HTTP header/IPv4 loopback relay, native InnerTube fallback, and single auto-retry
- Add libmpv diagnostic log capture and error_nonce deduplication
- Add built-in in-app Linux update checker and pkexec in-place package upgrader

* Fri Jan 01 2027 halildnm <https://github.com/halildnm/Notava> - 1.0.0~alpha.1.1-1
- Hotfix: force LC_NUMERIC=C before initializing libmpv on comma-decimal locales

* Fri Jan 01 2027 halildnm <https://github.com/halildnm/Notava> - 1.0.0~alpha.1-1
- Initial Phase 1 Linux alpha release (GTK4/Libadwaita + libmpv + InnerTube + MPRIS2 + Tray)
