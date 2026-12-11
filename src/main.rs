//! Edit GUI — a native desktop text editor with the soul of Microsoft Edit.
//!
//! ```text
//! edit-gui [OPTIONS] [FILES...]
//!
//!   -h, --help              show this help
//!   -V, --version           print the version
//!       --demo              open the built-in demo buffer
//!       --find              open the find bar on start
//!       --open-dialog       open the file picker on start
//!       --screenshot PATH   render one frame to a PNG and exit
//! ```

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod about;
mod app;
mod clipboard;
mod completion;
mod file_dialog;
mod find;
mod fonts;
mod icon;
mod settings;
mod syntax;
mod tab;
mod theme;
mod treesitter;

use std::path::PathBuf;

use app::{EditApp, LaunchOptions};

fn main() -> eframe::Result {
    let (opts, exit) = parse_args();
    if exit {
        return Ok(());
    }

    let screenshot_mode = opts.screenshot.is_some();
    let mut viewport = eframe::egui::ViewportBuilder::default()
        .with_title("Edit GUI")
        .with_app_id("edit-gui")
        .with_icon(std::sync::Arc::new(icon::app_icon()))
        .with_min_inner_size([560.0, 340.0]);
    if screenshot_mode {
        // A fixed size keeps documentation screenshots reproducible on tiling WMs.
        viewport = viewport
            .with_inner_size([1180.0, 740.0])
            .with_min_inner_size([1180.0, 740.0])
            .with_max_inner_size([1180.0, 740.0])
            .with_resizable(false);
    } else {
        viewport = viewport.with_inner_size([1120.0, 760.0]);
    }
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "Edit GUI",
        options,
        Box::new(move |cc| Ok(Box::new(EditApp::new(cc, opts)))),
    )
}

fn parse_args() -> (LaunchOptions, bool) {
    let mut opts = LaunchOptions::default();
    let mut args = std::env::args_os().skip(1);
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("-h" | "--help") => {
                print_help();
                return (opts, true);
            }
            Some("-V" | "--version") => {
                println!("edit-gui {}", env!("CARGO_PKG_VERSION"));
                return (opts, true);
            }
            Some("--demo") => opts.demo = true,
            Some("--welcome") => {
                opts.demo = false;
                opts.welcome = true;
            }
            Some("--about") => opts.about = true,
            Some("--shortcuts") => opts.shortcuts = true,
            Some("--wrap") => opts.wrap = true,
            Some("--show-completion") => opts.show_completion = true,
            Some("--show-multi") => opts.show_multi = true,
            Some("--light") => opts.light = true,
            Some("--dark") => opts.light = false,
            Some("--find") => opts.open_find = true,
            Some("--replace") => {
                opts.open_find = true;
                opts.find_replace = true;
            }
            Some("--open-dialog") => opts.open_file_dialog = true,
            Some("--show-hidden") => opts.show_hidden = true,
            Some("--list-fonts") => {
                for choice in fonts::mono_choices() {
                    println!("{}", choice.name);
                }
                return (opts, true);
            }
            Some("--export-icon") => {
                let Some(path) = args.next() else {
                    eprintln!("--export-icon 需要输出路径");
                    return (opts, true);
                };
                match icon::export_png(std::path::Path::new(&path), 256) {
                    Ok(()) => println!("已写入图标 {}", std::path::Path::new(&path).display()),
                    Err(err) => eprintln!("{err}"),
                }
                return (opts, true);
            }
            Some("--screenshot") => {
                let Some(path) = args.next() else {
                    eprintln!("--screenshot 需要输出路径");
                    return (opts, true);
                };
                opts.screenshot = Some(PathBuf::from(path));
            }
            Some(other) if other.starts_with("--") => {
                eprintln!("未知参数：{other}");
                print_help();
                return (opts, true);
            }
            _ => opts.files.push(PathBuf::from(arg)),
        }
    }

    // A screenshot without an explicit buffer looks better with the demo open.
    if opts.screenshot.is_some() && opts.files.is_empty() && !opts.demo && !opts.welcome {
        opts.demo = true;
    }
    (opts, false)
}

fn print_help() {
    println!(
        "Edit GUI {version} — 简洁的桌面文本编辑器\n\n\
         用法: edit-gui [选项] [文件...]\n\n\
         选项:\n  \
           -h, --help            显示帮助\n  \
           -V, --version         显示版本\n      \
           --demo                打开内置示例缓冲区\n      \
           --welcome             显示欢迎页（不打开文件）\n      \
           --about               启动时打开“关于”对话框\n      \
           --shortcuts           启动时打开快捷键对话框\n      \
           --wrap                启动时开启自动换行\n      \
           --show-completion     截图用：打开补全弹窗\n      \
           --show-multi          截图用：演示多光标选择\n      \
           --light / --dark      指定主题\n      \
           --find                启动时打开查找栏\n      \
           --replace             启动时打开查找替换栏\n      \
           --open-dialog         启动时打开文件选择器\n      \
           --show-hidden         文件选择器显示点文件\n      \
           --list-fonts          列出可选的等宽字体后退出\n      \
           --screenshot <路径>   渲染一帧并保存为 PNG 后退出\n      \
           --export-icon <路径>  导出 256×256 应用图标 (PNG) 后退出\n",
        version = env!("CARGO_PKG_VERSION")
    );
}
