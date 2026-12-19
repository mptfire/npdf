Name:           npdf
Version:        0.1.0
Release:        1%{?dist}
Summary:        Fast, private, keyboard-first PDF viewer
License:        MIT
URL:            https://npdf.stevehodl.de
Source0:        https://github.com/mptfire/npdf/archive/refs/tags/v%{version}.tar.gz
Source1:        %{name}-%{version}-vendor.tar.zst
BuildRequires:  cargo
BuildRequires:  rust
BuildRequires:  gtk4-devel
BuildRequires:  pkgconf-pkg-config
BuildRequires:  desktop-file-utils
BuildRequires:  libappstream-glib
Requires:       gtk4
Requires:       hicolor-icon-theme

%description
npdf (NostrPDF) is a lightweight, keyboard-first PDF viewer written in Rust
with GTK 4 and PDFium. It supports outline navigation, links, search,
text selection, rotation, dark invert, encrypted PDFs and automatic reload.
A libpdfium.so is required at runtime (NPDF_PDFIUM_LIB or system library path).

%prep
%autosetup

%build
# S-08 / T7: COPR builders are network-isolated — build from the vendored
# crate tarball (create Source1 with: cargo vendor --locked vendor &&
# tar --zstd -cf npdf-0.1.0-vendor.tar.zst vendor — .cargo/config.toml is written below)
mkdir -p .cargo
cat > .cargo/config.toml <<'CFG'
[source.crates-io]
replace-with = "vendored-sources"

[source.vendored-sources]
directory = "vendor"
CFG
%{__tar} --zstd -xf %{SOURCE1} -C .
cargo build --release --offline

%install
install -Dm755 target/release/npdf %{buildroot}%{_bindir}/npdf
install -Dm644 data/de.npdf.viewer.desktop %{buildroot}%{_datadir}/applications/de.npdf.viewer.desktop
install -Dm644 data/de.npdf.viewer.metainfo.xml %{buildroot}%{_metainfodir}/de.npdf.viewer.metainfo.xml
install -Dm644 assets/icons/hicolor/scalable/apps/de.npdf.viewer.svg %{buildroot}%{_datadir}/icons/hicolor/scalable/apps/de.npdf.viewer.svg
install -Dm644 assets/icons/hicolor/symbolic/apps/de.npdf.viewer-symbolic.svg %{buildroot}%{_datadir}/icons/hicolor/symbolic/apps/de.npdf.viewer-symbolic.svg
for s in 16 24 32 48 64 128 256 512; do \
  install -Dm644 assets/icons/hicolor/${s}x${s}/apps/de.npdf.viewer.png %{buildroot}%{_datadir}/icons/hicolor/${s}x${s}/apps/de.npdf.viewer.png; \
done

%check
desktop-file-validate data/de.npdf.viewer.desktop
appstream-util validate data/de.npdf.viewer.metainfo.xml || true

%files
%license LICENSE
%doc README.md CHANGELOG.md
%{_bindir}/npdf
%{_datadir}/applications/de.npdf.viewer.desktop
%{_metainfodir}/de.npdf.viewer.metainfo.xml
%{_datadir}/icons/hicolor/scalable/apps/de.npdf.viewer.svg
%{_datadir}/icons/hicolor/symbolic/apps/de.npdf.viewer-symbolic.svg
%{_datadir}/icons/hicolor/16x16/apps/de.npdf.viewer.png
%{_datadir}/icons/hicolor/24x24/apps/de.npdf.viewer.png
%{_datadir}/icons/hicolor/32x32/apps/de.npdf.viewer.png
%{_datadir}/icons/hicolor/48x48/apps/de.npdf.viewer.png
%{_datadir}/icons/hicolor/64x64/apps/de.npdf.viewer.png
%{_datadir}/icons/hicolor/128x128/apps/de.npdf.viewer.png
%{_datadir}/icons/hicolor/256x256/apps/de.npdf.viewer.png
%{_datadir}/icons/hicolor/512x512/apps/de.npdf.viewer.png

%changelog
* Fri Dec 18 2026 mptfire <263163432+mptfire@users.noreply.github.com> - 0.1.0-1
- Initial package (M5 rehearsal draft)
