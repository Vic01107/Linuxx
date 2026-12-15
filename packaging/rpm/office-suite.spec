Name:           office-suite
Version:        0.1.0
Release:        1%{?dist}
Summary:        Native Linux office suite (Writer, Calc, Impress, PDF)

License:        MPL-2.0
URL:            https://github.com/Vic01107/Linuxx
Source0:        %{name}-%{version}.tar.gz

BuildRequires:  gcc, gcc-c++, make, pkgconfig
BuildRequires:  gtk4-devel >= 4.10
BuildRequires:  libadwaita-devel >= 1.4
BuildRequires:  webkit2gtk4.1-devel
BuildRequires:  pango-devel
BuildRequires:  cairo-devel
BuildRequires:  graphene-devel
BuildRequires:  gdk-pixbuf2-devel
BuildRequires:  openssl-devel
BuildRequires:  libnotify-devel
BuildRequires:  pdfium-devel
BuildRequires:  cargo >= 1.70
BuildRequires:  rust >= 1.70

Requires:       gtk4 >= 4.10
Requires:       libadwaita >= 1.4
Requires:       webkit2gtk4.1
Requires:       pango
Requires:       cairo
Requires:       graphene
Requires:       gdk-pixbuf2
Requires:       openssl-libs
Requires:       pdfium

%description
Complete office suite with:
- Writer: Rich text editor with ODT/DOCX support
- Calc: Spreadsheet with 150+ functions, charts, pivot tables
- Impress: Presentation editor with PPTX/ODP support
- PDF: Viewer/editor with annotations, forms, reorganization

Single-window tabbed interface, MVC architecture, native GTK4/libadwaita.

%prep
%autosetup -p1

%build
export CARGO_HOME=%{_builddir}/%{name}-%{version}/.cargo
cargo build --release --features "xlsx docx pptx odp ocr"

%install
rm -rf %{buildroot}
mkdir -p %{buildroot}/%{_bindir}
mkdir -p %{buildroot}/%{_datadir}/applications
mkdir -p %{buildroot}/%{_datadir}/icons/hicolor/256x256/apps
mkdir -p %{buildroot}/%{_datadir}/metainfo

install -m 755 target/release/office-suite %{buildroot}/%{_bindir}/office-suite

cat > %{buildroot}/%{_datadir}/applications/com.vic01107.OfficeSuite.desktop << 'EOF'
[Desktop Entry]
Type=Application
Name=Office Suite
GenericName=Office Suite
Comment=Native Linux office suite with Writer, Calc, Impress, PDF
Exec=office-suite
Icon=com.vic01107.OfficeSuite
Terminal=false
Categories=Office;WordProcessor;Spreadsheet;Presentation;Graphics;Viewer;
MimeType=application/vnd.oasis.opendocument.text;application/vnd.openxmlformats-officedocument.wordprocessingml.document;application/vnd.oasis.opendocument.spreadsheet;application/vnd.openxmlformats-officedocument.spreadsheetml.sheet;application/vnd.oasis.opendocument.presentation;application/vnd.openxmlformats-officedocument.presentationml.presentation;application/pdf;
StartupNotify=true
EOF

cat > %{buildroot}/%{_datadir}/metainfo/com.vic01107.OfficeSuite.metainfo.xml << 'EOF'
<?xml version="1.0" encoding="UTF-8"?>
<component type="desktop-application">
  <id>com.vic01107.OfficeSuite</id>
  <name>Office Suite</name>
  <summary>Native Linux office suite</summary>
  <description>
    <p>Complete office suite with Writer (documents), Calc (spreadsheets), Impress (presentations), and PDF viewer/editor.</p>
    <p>Single-window tabbed interface, MVC architecture, native GTK4/libadwaita.</p>
    <p>Supports ODT, DOCX, XLSX, PPTX, ODP, PDF formats.</p>
  </description>
  <launchable type="desktop-id">com.vic01107.OfficeSuite.desktop</launchable>
  <url type="homepage">https://github.com/Vic01107/Linuxx</url>
  <url type="bugtracker">https://github.com/Vic01107/Linuxx/issues</url>
  <provides>
    <binary>office-suite</binary>
  </provides>
  <releases>
    <release version="%{version}" date="%{date}"/>
  </releases>
</component>
EOF

# Icon placeholder (reemplazar con icono real)
# install -m 644 packaging/icon.png %{buildroot}/%{_datadir}/icons/hicolor/256x256/apps/com.vic01107.OfficeSuite.png

%files
%license LICENSE
%doc README.md
%{_bindir}/office-suite
%{_datadir}/applications/com.vic01107.OfficeSuite.desktop
%{_datadir}/metainfo/com.vic01107.OfficeSuite.metainfo.xml
# %{_datadir}/icons/hicolor/256x256/apps/com.vic01107.OfficeSuite.png

%changelog
* Sat Dec 14 2026 Vic01107 <vic01107@users.noreply.github.com> - 0.1.0-1
- Initial release