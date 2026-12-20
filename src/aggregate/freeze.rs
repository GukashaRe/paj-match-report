//! 隐藏分冻结检测：连续若干局隐藏分完全不变（零方差）的区间。

use crate::model::Match;

// ───────────────────────────── 隐藏分冻结 ─────────────────────────────

#[derive(Debug, Clone)]
pub struct FreezeSpan {
    pub elo: f64,
    /// 起始局在序列中的下标（0 起）
    pub start: usize,
    /// 连续局数
    pub len: usize,
    pub start_time: String,
    pub end_time: String,
    pub rank_from: Option<f64>,
    pub rank_to: Option<f64>,
    pub wins: usize,
    pub games: usize,
}

/// 一局观测：(局下标, 对局, 隐藏分, 段位, 是否获胜)
type Observation<'a> = (usize, &'a Match, Option<f64>, Option<f64>, bool);

/// 找出某人隐藏分「连续不变」的所有区间（长度 ≥ min_len），按长度降序。
pub fn detect_freezes(matches: &[Match], target: &str, min_len: usize) -> Vec<FreezeSpan> {
    // 抽取该玩家按时间顺序的观测
    let mut series: Vec<Observation> = Vec::new();
    for (i, m) in matches.iter().enumerate() {
        let me = m
            .allies
            .iter()
            .chain(m.enemies.iter())
            .find(|p| p.guid == target);
        if let Some(p) = me {
            series.push((i, m, p.model_rank_elo, p.rank_level, m.win == Some(true)));
        }
    }

    let mut spans: Vec<FreezeSpan> = Vec::new();
    let mut start = 0usize;
    while start < series.len() {
        let elo = match series[start].2 {
            Some(e) if e > 0.0 => e,
            _ => {
                start += 1;
                continue;
            }
        };
        let mut end = start + 1;
        while end < series.len()
            && series[end]
                .2
                .map(|e| (e - elo).abs() < 1e-9)
                .unwrap_or(false)
        {
            end += 1;
        }
        let len = end - start;
        if len >= min_len {
            let wins = series[start..end].iter().filter(|x| x.4).count();
            spans.push(FreezeSpan {
                elo,
                start: series[start].0,
                len,
                start_time: fmt_point(&series[start].1.date, &series[start].1.time),
                end_time: fmt_point(&series[end - 1].1.date, &series[end - 1].1.time),
                rank_from: series[start].3,
                rank_to: series[end - 1].3,
                wins,
                games: len,
            });
        }
        start = end;
    }

    spans.sort_by(|a, b| b.len.cmp(&a.len).then_with(|| a.start.cmp(&b.start)));
    spans
}

fn fmt_point(date: &str, time: &str) -> String {
    let t: String = time.chars().take(8).collect();
    if date.is_empty() {
        t
    } else {
        format!("{} {}", date, t)
    }
}
