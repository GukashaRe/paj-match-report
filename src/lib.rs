//! paj-match-report 库：日志解析 + 报表渲染。
//!
//! 对外主要入口：
//! * [`logparse::scan_log`] —— 把日志文本解析成对局列表
//! * [`report::render_full`] —— 渲染完整报表
//! * [`selection::resolve_me`] —— 按 guid / 昵称解析「我」

pub mod aggregate;
pub mod discover;
pub mod logparse;
pub mod model;
pub mod pyval;
pub mod render;
pub mod report;
pub mod selection;
pub mod util;
