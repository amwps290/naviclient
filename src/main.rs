#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

// i18n：编译期嵌入 locales/*.yml；t! 缺键回退原文（键即英文）。
// 必须在 crate root 声明，子模块里 t! 才能解析 crate::_rust_i18n_try_translate。
rust_i18n::i18n!["locales", fallback = "en"];

mod api;
mod audio;
mod backup;
mod bilibili_check;
mod bilibili_login_web;
mod config;
mod cpui_app;
mod diagnostics;
#[cfg(test)]
mod i18n_tests;
mod import;
mod listening_stats;
mod local_playlists;
mod logging;
mod lyrics;
mod memory_stats;
mod models;
mod notify;
mod offline;
mod playback_timeline;
mod playlist;
pub mod recommendation;
mod secrets;
mod single_instance;
pub mod source;
#[cfg(test)]
mod test_support;
mod tray;

fn main() {
    if bilibili_check::try_run() {
        return;
    }
    if bilibili_login_web::try_run() {
        return;
    }
    let file_logging = config::load().log_to_file;
    match logging::init(file_logging) {
        Ok(path) => log::info!(
            "application starting; file_logging={file_logging} log_file={}",
            path.display()
        ),
        Err(error) => eprintln!("failed to initialize logging: {error:#}"),
    }

    // 单实例：若已有实例在运行，通知其激活窗口后退出。
    if std::env::var("NAVI_TEST_MULTI").is_err() && single_instance::acquire() {
        log::info!("another instance is already running; activating it and exiting");
        return;
    }

    // CPUI 使用 winit 事件循环，必须在主线程运行。
    if let Err(error) = cpui_app::run() {
        log::error!("CPUI application exited with error: {error:#}");
        eprintln!("CPUI application exited with error: {error:#}");
    }
}
