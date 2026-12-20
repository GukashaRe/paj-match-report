//! 深度洞察表：S 组 vs 非 S 组、隐藏分冻结、历史趋势、每日汇总、玩家相遇、扫描摘要。
//!
//! 这些表的输入都是 `aggregate` 模块算出的统计结构（`SComp` / `FreezeSpan` /
//! `TrendPoint` / `DayStat` / `Encounter`），本模块只负责排版与上色。

use super::{palette_note, short_date, ScanSummary};
use crate::aggregate::*;
use crate::render::*;

/// 「S 组 vs 非 S 组」胜率对比（真人局、玩家·局 为观测单元）
pub fn render_s_comp(c: &SComp, color: bool) -> String {
    let mut rows: Vec<Vec<String>> = Vec::new();
    rows.push(vec![
        "S 组（is_supai=true）".to_string(),
        c.s.n.to_string(),
        c.s.wins.to_string(),
        format!("{:.0}%", c.s.rate() * 100.0),
    ]);
    rows.push(vec![
        "非 S 组".to_string(),
        c.non_s.n.to_string(),
        c.non_s.wins.to_string(),
        format!("{:.0}%", c.non_s.rate() * 100.0),
    ]);
    let delta = (c.s.rate() - c.non_s.rate()) * 100.0;
    rows.push(vec![
        "差值（S − 非 S）".to_string(),
        "—".to_string(),
        "—".to_string(),
        format!("{:+.1} pp", delta),
    ]);

    let t = build_table(
        vec!["分组".into(), "观测数".into(), "胜场".into(), "胜率".into()],
        rows,
        &[Align::Left, Align::Right, Align::Right, Align::Right],
    );

    let conclusion = if c.s.n < 5 || c.non_s.n < 5 {
        format!(
            "样本过小（S={} / 非S={} 个观测），结论不可用",
            c.s.n, c.non_s.n
        )
    } else if c.p < 0.05 {
        format!("z={:.2}, p={:.3} → 差异显著（p<0.05）", c.z, c.p)
    } else {
        format!("z={:.2}, p={:.3} → 差异不显著（p≥0.05）", c.z, c.p)
    };

    let mut out = String::new();
    out.push_str(&tint(t, color));
    out.push('\n');
    out.push_str(&palette_note(
        &format!(
            "  真人局 {} 局参与比较；{}；同局玩家共享胜负，p 值偏乐观。",
            c.games, conclusion
        ),
        color,
    ));
    out
}

/// 隐藏分冻结区间
pub fn render_freezes(spans: &[FreezeSpan], color: bool) -> String {
    let mut rows: Vec<Vec<String>> = Vec::new();
    for s in spans {
        let rank = match (s.rank_from, s.rank_to) {
            (Some(a), Some(b)) if (a - b).abs() < 1e-9 => format!("{}（未变）", a as i64),
            (Some(a), Some(b)) => format!("{} → {}", a as i64, b as i64),
            _ => "—".to_string(),
        };
        rows.push(vec![
            s.start_time.clone(),
            s.end_time.clone(),
            format!("{:.0}", s.elo),
            format!("{} 局", s.len),
            rank,
            format!("{}/{}", s.wins, s.games),
        ]);
    }

    let t = build_table(
        vec![
            "起始".into(),
            "结束".into(),
            "隐藏分".into(),
            "连续".into(),
            "期间段位".into(),
            "期间战绩".into(),
        ],
        rows,
        &[
            Align::Left,
            Align::Left,
            Align::Right,
            Align::Right,
            Align::Center,
            Align::Right,
        ],
    );

    let mut out = String::new();
    out.push_str(&tint(t, color));
    out.push('\n');
    if let Some(best) = spans.first() {
        out.push_str(&palette_note(
            &format!(
                "  最长冻结：隐藏分 {:.0} 连续 {} 局未变（{} → {}），期间段位 {}，战绩 {}/{}。零方差是强信号，但仍需更大样本佐证。",
                best.elo,
                best.len,
                best.start_time,
                best.end_time,
                match (best.rank_from, best.rank_to) {
                    (Some(a), Some(b)) if (a - b).abs() < 1e-9 => format!("{}（未变）", a as i64),
                    (Some(a), Some(b)) => format!("{} → {}", a as i64, b as i64),
                    _ => "—".to_string(),
                },
                best.wins,
                best.games
            ),
            color,
        ));
    }
    out
}

/// 时间趋势（按天或按批次分桶）
pub fn render_trends(points: &[TrendPoint], color: bool) -> String {
    let mut rows: Vec<Vec<String>> = Vec::new();
    for p in points {
        rows.push(vec![
            p.label.clone(),
            format!("{} 局", p.games),
            p.elo
                .map(|e| format!("{:.0}", e))
                .unwrap_or_else(|| "—".into()),
            p.human_rate
                .map(|r| format!("{:.0}%", r * 100.0))
                .unwrap_or_else(|| "—".into()),
            format!("{:.0}%", p.ai_ratio * 100.0),
            p.overall_rate
                .map(|r| format!("{:.0}%", r * 100.0))
                .unwrap_or_else(|| "—".into()),
        ]);
    }

    let t = build_table(
        vec![
            "时间桶".into(),
            "局数".into(),
            "隐藏分".into(),
            "真人局胜率".into(),
            "人机占比".into(),
            "总胜率".into(),
        ],
        rows,
        &[
            Align::Left,
            Align::Right,
            Align::Right,
            Align::Right,
            Align::Right,
            Align::Right,
        ],
    );

    let elos: Vec<f64> = points.iter().filter_map(|p| p.elo).collect();
    let human: Vec<f64> = points.iter().filter_map(|p| p.human_rate).collect();
    let ai: Vec<f64> = points.iter().map(|p| p.ai_ratio).collect();

    let mut out = String::new();
    out.push_str(&tint(t, color));
    out.push('\n');
    if points.len() > 1 {
        out.push_str(&palette_note(
            &format!("  隐藏分   {}", sparkline(&elos)),
            color,
        ));
        out.push('\n');
        out.push_str(&palette_note(
            &format!("  真人胜率 {}", sparkline(&human)),
            color,
        ));
        out.push('\n');
        out.push_str(&palette_note(
            &format!("  人机占比 {}", sparkline(&ai)),
            color,
        ));
        out.push('\n');
    } else {
        out.push_str(&palette_note(
            "  只有一个时间桶，趋势需要至少 2 天（或多批）日志。",
            color,
        ));
        out.push('\n');
    }
    out
}

/// 扫描摘要表
pub fn render_scan_summary(sum: &ScanSummary, color: bool) -> String {
    let rows: Vec<Vec<String>> = vec![
        vec!["扫描目录".into(), format!("{} 个", sum.dirs)],
        vec!["递归层数".into(), format!("{} 层", sum.depth)],
        vec!["检查文件".into(), format!("{} 个", sum.visited)],
        vec!["命中日志".into(), format!("{} 个", sum.files)],
        vec!["跳过：非日志".into(), format!("{} 个", sum.not_log)],
        vec!["跳过：异常".into(), format!("{} 个", sum.skipped.len())],
    ];

    let t = build_table(
        vec!["项目".into(), "数值".into()],
        rows,
        &[Align::Left, Align::Right],
    );

    let mut out = String::new();
    out.push_str(&tint(t, color));
    out.push('\n');

    if !sum.skipped.is_empty() {
        let shown = sum.skipped.len().min(10);
        out.push_str(&paint("  异常跳过项：", Style::Warn, color));
        out.push('\n');
        for item in sum.skipped.iter().take(shown) {
            out.push_str(&paint(&format!("    · {item}"), Style::Dim, color));
            out.push('\n');
        }
        if sum.skipped.len() > shown {
            out.push_str(&paint(
                &format!("    … 其余 {} 条略", sum.skipped.len() - shown),
                Style::Dim,
                color,
            ));
            out.push('\n');
        }
    }
    out
}

/// 每日汇总表（多天日志时出现）
pub fn render_daily(days: &[DayStat], color: bool) -> String {
    let mut rows: Vec<Vec<String>> = Vec::new();
    for d in days {
        let elo = match (d.first_elo, d.last_elo) {
            (Some(a), Some(b)) if (a - b).abs() < 1e-9 => format!("{:.0}", a),
            (Some(a), Some(b)) => format!("{:.0} → {:.0}（{:+.0}）", a, b, b - a),
            _ => "—".to_string(),
        };
        rows.push(vec![
            d.date.clone(),
            format!("{} 局", d.games),
            format!("{} 胜 {} 负", d.wins, d.losses),
            if d.wins + d.losses > 0 {
                format!("{:.0}%", d.wins as f64 / (d.wins + d.losses) as f64 * 100.0)
            } else {
                "—".to_string()
            },
            format!("{}/{}", d.human_games, d.ai_games),
            elo,
            format!("{:.0} 次", d.avg_stuck),
            d.avg_rtt_max
                .map(|r| format!("{:.0}ms", r))
                .unwrap_or_else(|| "—".into()),
        ]);
    }

    let t = build_table(
        vec![
            "日期".into(),
            "局数".into(),
            "战绩".into(),
            "胜率".into(),
            "真人/人机".into(),
            "隐藏分".into(),
            "平均卡顿".into(),
            "平均RTT峰值".into(),
        ],
        rows,
        &[
            Align::Left,
            Align::Right,
            Align::Center,
            Align::Right,
            Align::Center,
            Align::Right,
            Align::Right,
            Align::Right,
        ],
    );
    tint(t, color)
}

/// 玩家相遇表：跨局反复出现的其他真人
pub fn render_encounters(list: &[Encounter], color: bool) -> String {
    let mut rows: Vec<Vec<String>> = Vec::new();
    for e in list {
        rows.push(vec![
            e.name.clone(),
            format!("{} 局", e.games),
            format!("{}", e.as_ally),
            format!("{}", e.as_enemy),
            if e.games > 0 {
                format!("{:.0}%", e.wins as f64 / e.games as f64 * 100.0)
            } else {
                "—".to_string()
            },
            if e.last_seen.is_empty() {
                "—".to_string()
            } else {
                short_date(&e.last_seen).to_string()
            },
        ]);
    }

    let t = build_table(
        vec![
            "玩家".into(),
            "出场".into(),
            "队友".into(),
            "对手".into(),
            "所在阵营胜率".into(),
            "最近一次".into(),
        ],
        rows,
        &[
            Align::Left,
            Align::Right,
            Align::Right,
            Align::Right,
            Align::Right,
            Align::Center,
        ],
    );
    tint(t, color)
}
