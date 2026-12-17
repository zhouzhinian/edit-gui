# Edit GUI

给 [microsoft/edit](https://github.com/microsoft/edit) 写一个图形界面 —— 用 **Rust + egui/eframe** 从零实现的桌面文本编辑器。

microsoft/edit 本身是终端里的 TUI 程序（很好用，但只能在终端里用）。这个项目保留了它的视觉语言
——深蓝色的菜单栏与状态栏、深色编辑区、DOS 风格的「关于」对话框——同时给你一个真正能双击打开的窗口。

> Fedora 安装包：见 [Releases](https://github.com/zhouzhinian/edit-gui/releases)（`edit-gui-0.3.5-1.fc45.x86_64.rpm`）。

![主界面](docs/screenshot.png)

## 为什么不是给 edit 套个壳？

edit 是一个完整的终端应用，并没有对外提供可复用的 GUI 组件；把它塞进窗口只能得到「一个显示终端的窗口」，
还得自己实现终端模拟器。所以这里直接把编辑器该有的东西写了一遍：文本缓冲、撤销栈、语法高亮、
查找替换、文件读写全在 Rust 里完成，界面交给 egui 即时渲染。

## 功能

| 区域 | 能力 |
| --- | --- |
| 标签页 | 多标签、未保存圆点、中键关闭、`+` 新建、双击空白处新建 |
| 编辑 | 行号、当前行高亮、自动换行开关、字号缩放、撤销/重做 |
| 补全 | 输入两个字符后自动弹出候选，或 `Ctrl+Space` 手动触发；候选取自当前缓冲区 |
| 多光标 | `Ctrl+D` 在下一个匹配处加选区、`Ctrl+Shift+L` 选中全部匹配，此时输入会同时改掉所有选区 |
| 文件 | 新建/打开/保存/另存为/重新加载、最近打开、拖放文件、原子写入；文件选择器里 `Ctrl+H` 显示点文件 |
| 编码 | 自动识别 CRLF / CR / LF 并在保存时还原，保留 UTF-8 BOM，拒绝非法 UTF-8 |
| 查找 | 增量查找、区分大小写、全词匹配、匹配计数、命中项内联高亮、替换/全部替换 |
| 界面 | 深色 / 浅色主题、**等宽字体选择**（视图 → 字体）、内置文件选择器（不依赖 GTK 或 xdg-desktop-portal）、状态栏信息 |
| 文档 | 关于对话框（像素字体复古风）、快捷键一览、命令行 + 截图模式 |

### 语法高亮

两种引擎，自动选择语言：先看扩展名，再看文件名（`.bashrc`、`.zshrc`、`PKGBUILD` 这类无后缀文件），
最后读脚本的 `#!` 行（`#!/usr/bin/env python3` → Python）。

- **tree-sitter 语法树高亮**：Rust、Python、JavaScript、JSON、TOML、C、Go、KDL、Nix。
  真正的语法树，所以字符串里的 `//`、嵌套注释、多行结构都不会判断错。
- **内置词法器**：TypeScript、YAML、Markdown、C++、C#、Java、Shell、SQL、Lua、HTML、CSS、INI。
  单遍扫描，支持块注释、多行字符串、Rust 原始字符串、JSON 键、TOML 段、Markdown 标题与围栏代码块。

![KDL 与 Nix 高亮](docs/screenshot-languages.png)

## 快捷键

| 按键 | 功能 | 按键 | 功能 |
| --- | --- | --- | --- |
| `Ctrl+N` | 新建 | `Ctrl+Z` | 撤销 |
| `Ctrl+O` | 打开 | `Ctrl+Y` / `Ctrl+Shift+Z` | 重做 |
| `Ctrl+S` | 保存 | `Ctrl+X/C/V` | 剪切/复制/粘贴 |
| `Ctrl+Shift+S` | 另存为 | `Ctrl+A` | 全选 |
| `Ctrl+D` | 下一个匹配处加光标 |
| `Ctrl+Shift+L` | 选中所有匹配 |
| `Ctrl+Space` | 触发单词补全 |
| `Esc` | 清除多光标 / 关闭查找 |
| `Ctrl+W` | 关闭标签页 | `Ctrl+F` / `Ctrl+H` | 查找 / 替换 |
| `Ctrl+Q` | 退出 | `F3` / `Shift+F3` | 下一个 / 上一个匹配 |
| `Ctrl+Tab` | 下一个标签页 | `Ctrl+G` | 转到行 |
| `Ctrl+Shift+Tab` | 上一个标签页 | `Tab` / `Shift+Tab` | 增加 / 减少缩进 |
| `Ctrl+ +` / `Ctrl+ -` | 放大 / 缩小 | `Ctrl+0` | 重置字号 |
| `Ctrl+滚轮` | 调整字号 | `Esc` | 关闭查找栏 |

## 构建与运行

需要 Rust 工具链（edition 2024，Rust 1.95+）和 OpenGL/Wayland 或 X11 运行库。Fedora 上：

```bash
sudo dnf install libxkbcommon mesa-libGL
```

```bash
cd edit-gui
cargo run --release                      # 欢迎页
cargo run --release -- README.md        # 打开文件（不存在的路径会新建空缓冲区）
cargo run --release -- a.rs b.toml      # 多个标签页
```

首次构建需要联网下载依赖（`eframe` / `egui`、`tree-sitter` 及各语言语法、`image`、`arboard`）。

### 安装到桌面菜单

```bash
./install.sh
```

脚本会把二进制装到 `~/.local/bin/edit-gui`，并安装 `assets/edit-gui.desktop` 和图标到
`~/.local/share`，之后在应用菜单里搜「Edit GUI」即可。

### Fedora RPM

从 [Releases](https://github.com/zhouzhinian/edit-gui/releases) 下载 RPM（本地执行 `make-rpm.sh`
后也会出现在 `dist/`）：

```bash
sudo dnf install ./edit-gui-0.3.5-1.fc45.x86_64.rpm
```

包是用本地密钥之外的普通 `rpmbuild` 构建的、没有签名；如果 dnf 提示签名问题，可以
`sudo rpm -ivh ./edit-gui-0.3.5-1.fc45.x86_64.rpm` 安装。

安装后 `/usr/bin/edit-gui` 可用，应用菜单里也会出现「Edit GUI」。

自己重新打包：

```bash
./packaging/make-rpm.sh
```

脚本会先把 crate 依赖 `cargo vendor` 进源码 tarball 再调用 `rpmbuild`，因此 `%build` 阶段完全离线、
不依赖网络。spec 见 `packaging/edit-gui.spec`，产物写到 `dist/`。

### 命令行

```
edit-gui [选项] [文件...]

  -h, --help            帮助
  -V, --version         版本
      --demo            打开内置示例缓冲区
      --welcome         只显示欢迎页
      --find            启动时打开查找栏
      --replace         启动时打开查找替换栏
      --open-dialog     启动时打开文件选择器
      --wrap            启动时开启自动换行
      --light / --dark  指定主题
      --show-hidden     文件选择器显示点文件
      --list-fonts      列出可选的等宽字体后退出
      --about           启动时打开「关于」对话框
      --shortcuts       启动时打开快捷键对话框
      --screenshot <路径>   渲染一帧保存为 PNG 后退出
      --export-icon <路径>  导出 256×256 应用图标后退出
```

`--screenshot` 是给文档和视觉回归用的：窗口固定 1180×740，等淡入动画结束后从帧缓冲导出 PNG，
因此截图与显示器分辨率、合成器缩放都无关。

## 截图

| 查找 | 浅色主题 |
| --- | --- |
| ![查找](docs/screenshot-find.png) | ![浅色](docs/screenshot-light.png) |

| 单词补全 | 多光标 |
| --- | --- |
| ![补全](docs/screenshot-completion.png) | ![多光标](docs/screenshot-multi.png) |

| 文件选择器（显示点文件） | 关于 |
| --- | --- |
| ![文件选择器](docs/screenshot-hidden.png) | ![关于](docs/screenshot-about.png) |

### 图标

图标由 `packaging/make-icons.py` 用距离场生成，随包提供 16–256px 七个尺寸；
32px 以下换成简化的 `>_` 标记，避免文字缩成一条色带。

![图标尺寸](docs/screenshot-icon.png)

## 代码结构

```
src/main.rs        命令行参数、窗口选项、eframe 启动
src/app.rs         全部 UI：标签栏、菜单栏、编辑区、状态栏、对话框、快捷键
src/tab.rs         一个打开的文件：文本、脏标记、撤销栈、行列换算、原子保存
src/syntax.rs      词法器 + LayoutJob 构建（语法着色、查找高亮、多光标高亮都在这里合成）
src/treesitter.rs  tree-sitter 语法树高亮（9 种语言，按节点类型着色）
src/completion.rs  单词补全候选与 Ctrl+D 的单词/匹配查找
src/find.rs        查找/替换（区分大小写、全词、Unicode 偏移）
src/theme.rs       深/浅两套配色 + egui 样式
src/fonts.rs       系统字体探测（等宽 + CJK 回退）、字号与字体族设置
src/file_dialog.rs 内置文件选择器（打开 / 另存为，含覆盖确认）
src/about.rs       复古双线框「关于」对话框（内嵌 12px 像素字体）
src/clipboard.rs   读取系统剪贴板（菜单「粘贴」用）
src/icon.rs        内嵌的 PNG 图标（窗口/任务栏与菜单共用）
src/settings.rs    ~/.config/edit-gui/settings.conf（主题/字号/字体族/最近文件）

packaging/edit-gui.spec   Fedora RPM spec（依赖 vendor 进源码包，离线构建）
packaging/make-rpm.sh     一键打包脚本
packaging/make-icons.py   生成 16–256px 图标 + 矢量 SVG（无第三方依赖）
assets/edit-gui.desktop   桌面菜单项
assets/edit-gui.metainfo.xml  AppStream 元数据（软件中心展示用）
install.sh                装机脚本（二进制 + 菜单项 + 图标）
```

## 实现要点

- **行号与文本严格对齐。** 不自己算行高，而是拿 `TextEdit` 输出里的 `Galley`：遍历它的
  `PlacedRow`，按每个 row 的字符数与 `ends_with_newline` 累加得到字符偏移，再映射到行号。
  自动换行时续行不重复编号，滚动时行号跟着文本一起走。
- **每个标签页记住自己的光标与滚动位置**，靠给 `TextEdit` / `ScrollArea` 传按 tab id 派生的
  `Id` 实现，切回来仍是原来的位置。
- **撤销是快照式的**，0.7 秒内的连续输入合并成一步，按条数和总字节数双重封顶（32 MB），
  所以在超大文件上也不会吃光内存。
- **保存是原子的**：写同目录临时文件 → `fsync` → `rename`，中途断电不会留下半截文件；
  已有文件的权限位会被保留。
- **字体是探测出来的**：启动时扫描系统字体目录，优先 JetBrains Mono / Maple Mono / Iosevka 等，
  再挂一个 CJK 等宽字体做回退，中文路径和中文内容都不会出现豆腐块。扫到的等宽字体也会列进
  「视图 → 字体」，选完写进设置文件，下次启动直接生效；`--list-fonts` 可以打印这份清单。
- **不依赖系统对话框**，所以没有 GTK / portal 依赖，最小化的 Wayland 会话也能跑。
- **补全不需要语言服务器**：候选直接来自当前缓冲区的标识符（按出现频率排序），所以任何语言、
  任何文件都能用；配合 `Ctrl+Space` 手动触发。
- **多光标是“多选区”实现**：`Ctrl+D` / `Ctrl+Shift+L` 收集若干区间，之后的输入、退格、删除、
  回车会一次性作用到所有区间上，并且每个区间都有独立的高亮。

## 已知限制

- 还没有接入 LSP：没有诊断、语义补全、跳转定义；补全是基于缓冲区单词的补全。
- 多光标是「多选区」实现（`Ctrl+D` / `Ctrl+Shift+L`），不能像 VS Code 那样用鼠标随意添加任意光标。
- 树语法高亮覆盖 9 种语言，其余 12 种仍是词法级。
- 超大文件（几 MB 以上）每次按键都会重排，会明显变慢。
- 菜单里的「粘贴」通过 `arboard` 读剪贴板；Wayland 下如果合成器不支持 data-control 会失败，
  此时请用 `Ctrl+V`（走 egui 自己的粘贴事件）。
- 不检测外部修改冲突，需要手动「重新加载」。

## 与 Microsoft Edit 的关系

本项目是独立实现，**没有复用 edit 的任何代码**，只是在视觉和「简单编辑器」的定位上向它致敬。
如果你习惯终端，edit 依然更合适：单个二进制、零依赖、跨平台。这个项目面向的是「我就是想要一个窗口」的场景。

## 许可证

代码以 MIT 许可发布（见 `LICENSE`）。内嵌的 12px 像素字体
（`assets/fusion-pixel-subset.ttf`）来自 Fusion Pixel Font，遵循 SIL Open Font License 1.1，
许可证全文见 `assets/OFL.txt`。
