//! 报表渲染：把解析结果拼成给人看的表格。
//!
//! # 从哪里开始看
//! 唯一对外入口是 [`render_full`]——它按固定顺序调用下面各子模块的渲染函数。
//!
//! # 子模块
//! * [`card`]     —— 每局：服务器/环境档案、10 人明细、车队明细、个人定位
//! * [`network`]  —— 战斗服务器一览、全部网络连接清单
//! * [`summary`]  —— 对局总览、总体统计、分组统计、实验分布、玩家列表
//! * [`insights`] —— S 组对比、隐藏分冻结、历史趋势、每日汇总、玩家相遇、扫描摘要
//!
//! # 约定
//! * 所有 `render_*` 都是**纯函数**：输入数据切片 + `color: bool`，返回多行 `String`。
//!   没有全局状态，方便单独测试与复用。
//! * 表格统一走 [`crate::render::build_table`]（tabled）生成，再 [`crate::render::tint`]
//!   按行上色——先算宽度再上色，ANSI 不会破坏对齐。
//! * 「我」由 `Player::is_me` 标记（见 [`crate::selection::apply_me`]），报表只读这个布尔值。
//! * 单元格里的 `—` 表示「无数据」，不要和 `0` 混淆；均值统计统一用
//!   [`crate::util::collect`] 过滤掉人机与 0 分。

use crate::aggregate::*;
use crate::model::*;
use crate::render::*;

mod card;
mod insights;
mod network;
mod summary;

pub use card::*;
pub use insights::*;
pub use network::*;
pub use summary::*;

/// 2026-12-10 -> 12-10
pub(crate) fn short_date(d: &str) -> &str {
    if d.len() >= 10 {
        &d[5..]
    } else {
        d
    }
}

pub(crate) fn palette_note(text: &str, color: bool) -> String {
    paint(text, Style::Dim, color)
}

/// 指标选择器：(显示名, 从玩家取数值)
pub(crate) type PlayerMetric = (&'static str, fn(&Player) -> Option<f64>);

/// 局筛选器：(显示名, 判定函数)
pub(crate) type MatchFilter = (&'static str, fn(&Match) -> bool);

/// 报表头所需的元信息
pub struct Meta {
    pub file: String,
    pub lines: usize,
    pub bytes: usize,
    pub elapsed_ms: f64,
    /// 当前分析对象（昵称 + guid 片段）
    pub me: String,
    /// 分析对象出现在几局里
    pub me_games: usize,
    pub total_games: usize,
    /// 合并了几个日志文件
    pub merged_files: usize,
}

/// 目录批量扫描的摘要（只在 `--scan` / `--history` 模式下出现）
#[derive(Debug, Clone, Default)]
pub struct ScanSummary {
    pub dirs: usize,
    pub depth: usize,
    pub files: usize,
    pub visited: usize,
    pub not_log: usize,
    /// 需要提示的异常项（路径 + 原因）
    pub skipped: Vec<String>,
}

/// 附加分析块（群体对比 / 冻结 / 趋势 / 扫描摘要），按需出现
#[derive(Default)]
pub struct Extra {
    pub s_comp: Option<SComp>,
    pub freezes: Vec<FreezeSpan>,
    pub trends: Vec<TrendPoint>,
    /// 只输出汇总，不输出每局明细
    pub brief: bool,
    /// 目录扫描摘要
    pub scan: Option<ScanSummary>,
    /// 每日汇总（多天日志）
    pub daily: Vec<DayStat>,
    /// 跨局反复出现的玩家
    pub encounters: Vec<Encounter>,
}

/// 拼装完整报表
pub fn render_full(
    matches: &[Match],
    conns: &[Conn],
    problems: &[String],
    meta: &Meta,
    extra: &Extra,
    color: bool,
) -> String {
    let mut out = String::new();

    let merge_note = if meta.merged_files > 1 {
        format!("　合并 {} 个日志", meta.merged_files)
    } else {
        String::new()
    };
    out.push_str(&banner(
        "决战！平安京 · 对局档案（敌我数据 + 网络）",
        &format!(
            "日志 {}{}　{} 行 / {:.2} MB　对局 {} 局　解析 {:.0} ms",
            meta.file,
            merge_note,
            meta.lines,
            meta.bytes as f64 / 1024.0 / 1024.0,
            meta.total_games,
            meta.elapsed_ms
        ),
        color,
    ));
    out.push_str(&paint(
        &format!(
            "分析对象：{}　（出现在 {}/{} 局）　切换对象用 --me <昵称|guid>",
            meta.me, meta.me_games, meta.total_games
        ),
        Style::Dim,
        color,
    ));
    out.push('\n');

    if let Some(sum) = &extra.scan {
        out.push_str(&section("扫描摘要", color));
        out.push_str(&render_scan_summary(sum, color));
        out.push('\n');
    }

    if !extra.brief {
        for m in matches {
            out.push_str(&render_match(m, color));
        }
    }

    // ── 群体对比：S 组 vs 非 S 组 ──
    if let Some(c) = &extra.s_comp {
        out.push_str(&section("S 组 vs 非 S 组（真人局胜率）", color));
        out.push_str(&render_s_comp(c, color));
        out.push('\n');
    }

    // ── 隐藏分冻结 ──
    if !extra.freezes.is_empty() {
        out.push_str(&section("隐藏分冻结检测", color));
        out.push_str(&render_freezes(&extra.freezes, color));
        out.push('\n');
    }

    // ── 时间趋势 ──
    if !extra.trends.is_empty() {
        out.push_str(&section("历史趋势", color));
        out.push_str(&render_trends(&extra.trends, color));
        out.push('\n');
    }

    // ── 每日汇总（多天才有意义）──
    if extra.daily.len() > 1 {
        out.push_str(&section("每日汇总", color));
        out.push_str(&render_daily(&extra.daily, color));
        out.push('\n');
    }

    // ── 玩家相遇（跨局遇到的真人）──
    if !extra.encounters.is_empty() {
        out.push_str(&section("玩家相遇（反复出现的真人）", color));
        out.push_str(&render_encounters(&extra.encounters, color));
        out.push('\n');
    }

    out.push_str(&section("战斗服务器一览", color));
    out.push_str(&render_servers(matches, color));
    out.push('\n');

    out.push_str(&section("全部网络连接清单", color));
    out.push_str(&render_connections(conns, matches, color));
    out.push('\n');

    out.push_str(&section("分组统计（真人局 / 人机局）", color));
    out.push_str(&render_groups(matches, color));
    out.push('\n');

    out.push_str(&section("实验分组分布", color));
    out.push_str(&render_exp_stats(matches, color));
    out.push('\n');

    out.push_str(&section("全部对局一览", color));
    out.push_str(&render_overview(matches, color));
    out.push('\n');

    out.push_str(&section("总体统计", color));
    out.push_str(&render_summary(matches, color));

    if !problems.is_empty() {
        out.push('\n');
        out.push_str(&section("解析告警（已跳过，不影响其余数据）", color));
        for p in problems {
            out.push_str(&paint(&format!("  ! {p}"), Style::Warn, color));
            out.push('\n');
        }
    }

    out.push('\n');
    out.push_str(&paint(
        "  注：人机不计入均值；分数 0 记「—」；▶ = 分析对象；车队 A/B 相同 = 同一 group_guid；\n     \
         实验列 S=supai / L=连败补偿 / H=回流 / P<n>=proto 组；✓ = 我不弱于敌方最弱。",
        Style::Dim,
        color,
    ));
    out.push('\n');
    out
}
