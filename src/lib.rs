//! # paj-match-report 库
//!
//! 把《决战！平安京》客户端日志解析成结构化对局数据，再渲染成终端表格。
//! 命令行入口在 `src/main.rs`，本库不依赖命令行参数。
//!
//! ## 数据流（先看这里）
//!
//! ```text
//!  日志文本/文件
//!     │  logparse::sniff_file()      内容嗅探（不看扩展名）
//!     │  logparse::scan_text()       单文件 → ScanResult { matches, conns, problems }
//!     ▼
//!  Vec<Match> + Vec<Conn>
//!     │  aggregate::merge_matches()  多文件按 map_guid 去重、按日期排序、重编号
//!     │  aggregate::*                群体统计（S 组对比、冻结、趋势、每日、相遇…）
//!     │  selection::apply_me()       标记/切换分析对象「我」
//!     ▼
//!  report::render_full()  →  String（完整终端报表，tabled 渲染 + 渲染后上色）
//! ```
//!
//! ## 模块地图（新接手从哪读）
//!
//! | 想改什么 | 去哪 |
//! |---|---|
//! | 解析新日志事件 | `logparse/scan.rs` 的 if/else-if 链 + `model.rs` 的 `Match` 字段 |
//! | 加一列/一张表 | `report/` 下对应子模块（card / network / summary / insights） |
//! | 加统计口径 | `aggregate/` 下对应子模块 + `report/insights.rs` 渲染 |
//! | CLI 参数/帮助 | `main.rs`（参数循环）、`cli.rs`（帮助/发现/读取） |
//! | 目录扫描 | `discover.rs` |
//! | 内容嗅探规则 | `logparse/sniff.rs` |
//!
//! ## 对外主要入口
//!
//! * [`logparse::scan_log`] / [`logparse::scan_text`] —— 日志文本 → 对局
//! * [`aggregate::merge_matches`] —— 多文件合并去重
//! * [`selection::resolve_me`] + [`selection::apply_me`] —— 指定并标记「我」
//! * [`report::render_full`] —— 拼装完整报表
//!
//! 更完整的架构说明、日志事件对照表和「加功能 checklist」见仓库 `docs/ARCHITECTURE.md`。

pub mod aggregate;
pub mod discover;
pub mod logparse;
pub mod model;
pub mod pyval;
pub mod render;
pub mod report;
pub mod selection;
pub mod util;
