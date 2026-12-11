%global debug_package %{nil}

Name:           edit-gui
Version:        0.3.5
Release:        1%{?dist}
Summary:        Native GUI text editor inspired by Microsoft Edit

License:        MIT
URL:            https://github.com/zhouzhinian/edit-gui
Source0:        %{name}-%{version}.tar.gz

BuildRequires:  cargo
BuildRequires:  rust
BuildRequires:  gcc

# OpenGL and keyboard handling are loaded at runtime; X11/Wayland and the
# drivers are only needed on the machines that actually show a window.
Requires:       libglvnd-egl
Requires:       libxkbcommon
Recommends:     libglvnd-glx
Recommends:     libwayland-client
Recommends:     libX11
Recommends:     mesa-dri-drivers
Recommends:     google-noto-sans-mono-cjk-vf-fonts
Recommends:     google-noto-sans-cjk-vf-fonts

%description
Edit GUI is a native desktop text editor written in Rust with egui. It aims to
feel like Microsoft Edit — dark editing surface, deep blue menu and status bar,
retro About dialog — while being a normal windowed application.

Features include multiple tabs, syntax highlighting for 21 languages, find and
replace with inline match highlighting, dark and light themes, atomic saves that
preserve CRLF line endings and the UTF-8 BOM, and a built-in file picker that
does not depend on GTK or xdg-desktop-portal.

%description -l zh_CN
Edit GUI 是用 Rust + egui 写的桌面文本编辑器，视觉上致敬 microsoft/edit：
深色编辑区、深蓝色菜单栏与状态栏、复古「关于」对话框。

支持多标签页、21 种语言的语法高亮、带内联高亮的查找替换、深色/浅色主题、
保留 CRLF 换行与 UTF-8 BOM 的原子保存，以及不依赖 GTK 的內置文件选择器。

%prep
%autosetup -n %{name}-%{version}

%build
export CARGO_HOME="$PWD/.cargo-home"
export CARGO_NET_OFFLINE=true
cargo build --release --locked --offline --bin %{name}

%install
install -Dpm 0755 target/release/%{name} %{buildroot}%{_bindir}/%{name}
install -Dpm 0644 assets/%{name}.desktop %{buildroot}%{_datadir}/applications/%{name}.desktop
install -Dpm 0644 assets/%{name}.metainfo.xml %{buildroot}%{_metainfodir}/%{name}.metainfo.xml
install -Dpm 0644 assets/%{name}.svg \
    %{buildroot}%{_datadir}/icons/hicolor/scalable/apps/%{name}.svg
install -Dpm 0644 assets/%{name}.png %{buildroot}%{_datadir}/pixmaps/%{name}.png
install -Dpm 0644 assets/%{name}.png \
    %{buildroot}%{_datadir}/icons/hicolor/256x256/apps/%{name}.png
for size in 16 24 32 48 64 128; do
    install -Dpm 0644 assets/icons/$size/%{name}.png \
        %{buildroot}%{_datadir}/icons/hicolor/${size}x${size}/apps/%{name}.png
done

%files
%license LICENSE
%doc README.md
%{_bindir}/%{name}
%{_datadir}/applications/%{name}.desktop
%{_datadir}/icons/hicolor/16x16/apps/%{name}.png
%{_datadir}/icons/hicolor/24x24/apps/%{name}.png
%{_datadir}/icons/hicolor/32x32/apps/%{name}.png
%{_datadir}/icons/hicolor/48x48/apps/%{name}.png
%{_datadir}/icons/hicolor/64x64/apps/%{name}.png
%{_datadir}/icons/hicolor/128x128/apps/%{name}.png
%{_datadir}/icons/hicolor/256x256/apps/%{name}.png
%{_datadir}/icons/hicolor/scalable/apps/%{name}.svg
%{_datadir}/pixmaps/%{name}.png
%{_metainfodir}/%{name}.metainfo.xml

%changelog
* Sat Dec 12 2026 zhouzhinian <zhou_zhinian@163.com> - 0.3.5-1
- View -> 字体: pick any monospace family found on the system, remembered in
  the settings file; --list-fonts prints the candidates

* Sat Dec 12 2026 zhouzhinian <zhou_zhinian@163.com> - 0.3.4-1
- Recognise dotfiles (.bashrc, .zshrc, .profile, PKGBUILD, ...) and scripts by
  their #! line, instead of opening them as plain text

* Sat Dec 12 2026 zhouzhinian <zhou_zhinian@163.com> - 0.3.3-1
- Ship a scalable SVG icon and a /usr/share/pixmaps fallback, so launchers that
  do not resolve hicolor theme icons (fuzzel and friends) still find it

* Sat Dec 12 2026 zhouzhinian <zhou_zhinian@163.com> - 0.3.2-1
- New application artwork, used for the window icon as well as the menu entry
- The icon is embedded in the binary, so both can no longer drift apart

* Sat Dec 12 2026 zhouzhinian <zhou_zhinian@163.com> - 0.3.1-1
- File picker: show dotfiles with Ctrl+H, remember the preference
- File picker: expand a leading ~ in typed paths

* Sat Dec 12 2026 zhouzhinian <zhou_zhinian@163.com> - 0.3.0-1
- Tree-sitter highlighting for KDL and Nix

* Sat Dec 12 2026 zhouzhinian <zhou_zhinian@163.com> - 0.2.0-1
- Tree-sitter highlighting for Rust, Python, JavaScript, JSON, TOML, C and Go
- Word completion popup (Ctrl+Space, automatic while typing)
- Multi-selection editing (Ctrl+D, Ctrl+Shift+L) with batch typing

* Sat Dec 12 2026 zhouzhinian <zhou_zhinian@163.com> - 0.1.0-1
- Initial package: tabs, syntax highlighting, find/replace, themes, atomic saves
