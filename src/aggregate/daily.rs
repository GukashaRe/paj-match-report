//! 每日汇总。

use super::me_in;
use crate::model::Match;
use crate::util::mean;

// ───────────────────────────── 每日汇总 / 玩家相遇 ─────────────────────────────

/// 一天（或一个日期）的汇总
#[derive(Debug, Clone, Default)]
pub struct DayStat {
    pub date: String,
    pub games: usize,
    pub wins: usize,
    pub losses: usize,
    pub human_games: usize,
    pub ai_games: usize,
    /// 当天第一局 / 最后一局的隐藏分
    pub first_elo: Option<f64>,
    pub last_elo: Option<f64>,
    pub avg_stuck: f64,
    pub avg_rtt_max: Option<f64>,
}

/// 按日期聚合（用于多天日志的「每日汇总」表）
pub fn daily_stats(matches: &[Match], target: &str) -> Vec<DayStat> {
    let mut dates: Vec<String> = Vec::new();
    for m in matches {
        let d = if m.date.is_empty() {
            "未知日期".to_string()
        } else {
            m.date.clone()
        };
        if !dates.contains(&d) {
            dates.push(d);
        }
    }
    dates.sort();

    dates
        .into_iter()
        .map(|d| {
            let list: Vec<&Match> = matches
                .iter()
                .filter(|m| {
                    let md = if m.date.is_empty() {
                        "未知日期".to_string()
                    } else {
                        m.date.clone()
                    };
                    md == d
                })
                .collect();
            let wins = list.iter().filter(|m| m.win == Some(true)).count();
            let losses = list.iter().filter(|m| m.win == Some(false)).count();
            let human_games = list.iter().filter(|m| !m.is_ai_game()).count();
            let ai_games = list.len() - human_games;
            let elos: Vec<f64> = list
                .iter()
                .filter_map(|m| me_in(m, target).and_then(|p| p.model_rank_elo))
                .filter(|v| *v > 0.0)
                .collect();
            let stuck_sum: f64 = list.iter().map(|m| m.net.count as f64).sum();
            let rtts: Vec<f64> = list
                .iter()
                .filter(|m| m.net.rtt_max > 0.0)
                .map(|m| m.net.rtt_max)
                .collect();
            DayStat {
                date: d,
                games: list.len(),
                wins,
                losses,
                human_games,
                ai_games,
                first_elo: elos.first().copied(),
                last_elo: elos.last().copied(),
                avg_stuck: if list.is_empty() {
                    0.0
                } else {
                    stuck_sum / list.len() as f64
                },
                avg_rtt_max: mean(&rtts),
            }
        })
        .collect()
}
