//! 日志解析：把一份客户端日志文本变成 [`ScanResult`]（对局 + 连接 + 告警）。
//!
//! 对外入口：
//! * [`scan_text`] —— 带来源文件名的扫描（多文件合并用），见 [`scan`] 模块
//! * [`scan_log`]  —— 单文件扫描（source 留空）
//! * [`sniff_file`] / [`looks_like_game_log`] —— 内容嗅探，见 [`sniff`] 模块
//!
//! 一次扫描只处理一个文件；跨文件合并/去重由 [`crate::aggregate::merge_matches`] 完成。

mod scan;
mod sniff;

pub use scan::*;
pub use sniff::*;

use crate::model::{Conn, Match};

/// 一次扫描的全部产出。
#[derive(Debug, Default)]
pub struct ScanResult {
    pub matches: Vec<Match>,
    pub conns: Vec<Conn>,
    /// 解析过程中的非致命问题（不会中断报表）
    pub problems: Vec<String>,
}

/// 单文件扫描（source 留空）
pub fn scan_log(text: &str) -> ScanResult {
    scan_text(text, "")
}
