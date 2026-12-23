Name:           vanish-buster
Version:        @VERSION@
Release:        1%{?dist}
Summary:        Uninstaller app for Linux
License:        GPL-3.0-or-later
URL:            https://github.com/HtoZ27/Vanish-Buster
Source0:        %{name}-%{version}.tar.gz
BuildArch:      x86_64

# The reverse-DNS identifier of the desktop entry and of AppStream.
%define app_id io.github.vanishbuster.VanishBuster

# Cargo already builds and strips the binaries. Without this, rpmbuild on
# openSUSE/Fedora creates an empty vanish-buster-debugsource subpackage.
%define debug_package %{nil}

# The X11 library has a different package name on SUSE. The Vulkan loader is
# opened at run time, so it is recommended rather than required: the window
# falls back to OpenGL when Vulkan cannot start instead of the package manager
# refusing to install.
%if 0%{?suse_version}
Requires:       libX11-6
Recommends:     libvulkan1
%else
Requires:       libX11
Recommends:     vulkan-loader
%endif
Requires:       glibc

%description
VanishBuster lists the programs installed by the package managers of a
Linux system and removes the ones you choose through the real package
manager of the distribution. It does not delete files behind the back of
the package manager and does not bypass polkit.

%prep
%setup -q

%install
rm -rf %{buildroot}
mkdir -p %{buildroot}%{_bindir}
install -m755 bin/vanish-buster %{buildroot}%{_bindir}/vanish-buster
install -m755 bin/vanish-buster-gui %{buildroot}%{_bindir}/vanish-buster-gui

mkdir -p %{buildroot}%{_datadir}/applications
install -m644 share/applications/%{app_id}.desktop \
    %{buildroot}%{_datadir}/applications/%{app_id}.desktop

mkdir -p %{buildroot}%{_datadir}/metainfo
install -m644 share/metainfo/%{app_id}.metainfo.xml \
    %{buildroot}%{_datadir}/metainfo/%{app_id}.metainfo.xml

mkdir -p %{buildroot}%{_datadir}/doc/vanish-buster
install -m644 share/doc/vanish-buster/README.md \
    %{buildroot}%{_datadir}/doc/vanish-buster/README.md
install -m644 share/doc/vanish-buster/LICENSE \
    %{buildroot}%{_datadir}/doc/vanish-buster/LICENSE
install -m644 share/doc/vanish-buster/NOTICE.md \
    %{buildroot}%{_datadir}/doc/vanish-buster/NOTICE.md
install -m644 share/doc/vanish-buster/THIRD-PARTY-NOTICES.md \
    %{buildroot}%{_datadir}/doc/vanish-buster/THIRD-PARTY-NOTICES.md
mkdir -p %{buildroot}%{_datadir}/doc/vanish-buster/licenses
install -m644 share/doc/vanish-buster/licenses/* \
    %{buildroot}%{_datadir}/doc/vanish-buster/licenses/

mkdir -p %{buildroot}%{_datadir}/fonts/vanish-buster
install -m644 share/fonts/vanish-buster/*.ttf \
    %{buildroot}%{_datadir}/fonts/vanish-buster/

for size in 32 48 64 128 256 512; do
    mkdir -p %{buildroot}%{_datadir}/icons/hicolor/${size}x${size}/apps
    install -m644 share/icons/hicolor/${size}x${size}/apps/%{app_id}.png \
        %{buildroot}%{_datadir}/icons/hicolor/${size}x${size}/apps/%{app_id}.png
done

%files
%{_bindir}/vanish-buster
%{_bindir}/vanish-buster-gui
%{_datadir}/applications/%{app_id}.desktop
%{_datadir}/metainfo/%{app_id}.metainfo.xml
%dir %{_datadir}/doc/vanish-buster
%dir %{_datadir}/doc/vanish-buster/licenses
%{_datadir}/doc/vanish-buster/README.md
%{_datadir}/doc/vanish-buster/LICENSE
%{_datadir}/doc/vanish-buster/NOTICE.md
%{_datadir}/doc/vanish-buster/THIRD-PARTY-NOTICES.md
%{_datadir}/doc/vanish-buster/licenses/*
%dir %{_datadir}/fonts/vanish-buster
%{_datadir}/fonts/vanish-buster/*.ttf
%{_datadir}/icons/hicolor/32x32/apps/%{app_id}.png
%{_datadir}/icons/hicolor/48x48/apps/%{app_id}.png
%{_datadir}/icons/hicolor/64x64/apps/%{app_id}.png
%{_datadir}/icons/hicolor/128x128/apps/%{app_id}.png
%{_datadir}/icons/hicolor/256x256/apps/%{app_id}.png
%{_datadir}/icons/hicolor/512x512/apps/%{app_id}.png

%changelog
* Thu Nov 19 2026 HtoZ27 <HtoZ27@users.noreply.github.com> - @VERSION@-1
- First release.
