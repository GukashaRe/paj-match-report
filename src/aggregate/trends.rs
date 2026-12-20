//! 时间趋势分桶与迷你 sparkline。

use crate::model::Match;

// ───────────────────────────── 时间趋势 ─────────────────────────────

#[derive(Debug, Clone)]
pub struct TrendPoint {
    pub label: String,
    pub games: usize,
    /// 该桶内我的隐藏分（取首局）
    pub elo: Option<f64>,
    /// 真人局胜率
    pub human_rate: Option<f64>,
    /// 人机局占比
    pub ai_ratio: f64,
    pub overall_rate: Option<f64>,
}

/// 按天分桶；若只有一天，则退化为「每 bucket_size 局」一桶。
pub fn trends(matches: &[Match], target: &str) -> Vec<TrendPoint> {
    let mut days: Vec<String> = Vec::new();
    for m in matches {
        if !days.contains(&m.date) {
            days.push(m.date.clone());
        }
    }
    let multi_day = days.len() > 1 && days.iter().any(|d| !d.is_empty());

    let buckets: Vec<(String, Vec<&Match>)> = if multi_day {
        let mut v: Vec<(String, Vec<&Match>)> = Vec::new();
        for d in days {
            let list: Vec<&Match> = matches.iter().filter(|m| m.date == d).collect();
            let label = if d.is_empty() {
                "未知日期".to_string()
            } else {
                d
            };
            v.push((label, list));
        }
        v
    } else {
        let size = if matches.len() <= 8 {
            matches.len().max(1)
        } else {
            8
        };
        matches
            .chunks(size)
            .enumerate()
            .map(|(i, chunk)| {
                let from = i * size + 1;
                let to = from + chunk.len() - 1;
                (
                    format!("第 {from}–{to} 局"),
                    chunk.iter().collect::<Vec<_>>(),
                )
            })
            .collect()
    };

    buckets
        .into_iter()
        .map(|(label, list)| {
            let games = list.len();
            let wins = list.iter().filter(|m| m.win == Some(true)).count();
            let known = list.iter().filter(|m| m.win.is_some()).count();
            let human: Vec<&&Match> = list
                .iter()
                .filter(|m| !m.is_ai_game() && m.win.is_some())
                .collect();
            let human_wins = human.iter().filter(|m| m.win == Some(true)).count();
            let ai = list.iter().filter(|m| m.is_ai_game()).count();
            let elo = list.iter().find_map(|m| {
                m.allies
                    .iter()
                    .chain(m.enemies.iter())
                    .find(|p| p.guid == target)
                    .and_then(|p| p.model_rank_elo)
                    .filter(|v| *v > 0.0)
            });
            TrendPoint {
                label,
                games,
                elo,
                human_rate: if human.is_empty() {
                    None
                } else {
                    Some(human_wins as f64 / human.len() as f64)
                },
                ai_ratio: if games == 0 {
                    0.0
                } else {
                    ai as f64 / games as f64
                },
                overall_rate: if known == 0 {
                    None
                } else {
                    Some(wins as f64 / known as f64)
                },
            }
        })
        .collect()
}

/// 把一组 0–1 或任意数值映射成 ▁▂▃▄▅▆▇█ 迷你图
pub fn sparkline(values: &[f64]) -> String {
    const CH: [char; 8] = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];
    if values.is_empty() {
        return String::new();
    }
    let min = values.iter().cloned().fold(f64::INFINITY, f64::min);
    let max = values.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
    let span = max - min;
    values
        .iter()
        .map(|v| {
            let idx = if span <= f64::EPSILON {
                4
            } else {
                (((v - min) / span) * 7.0).round() as usize
            };
            CH[idx.min(7)]
        })
        .collect()
}
