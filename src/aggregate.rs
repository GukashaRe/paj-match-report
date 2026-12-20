//! 跨局/跨文件的群体统计：合并去重、实验组对比、隐藏分冻结、时间趋势。

use std::collections::BTreeMap;

use crate::model::{Match, Player};
use crate::util::{collect, mean};

// ───────────────────────────── 合并与排序 ─────────────────────────────

/// 合并多个 ScanResult 的对局：按 map_guid 去重、按（日期, 时刻）排序、重编序号。
///
/// 去重键优先级：`map_guid`（全局唯一）→ `cid + match_id + time`（老日志没 map_guid 时）。
pub fn merge_matches(sources: Vec<Vec<Match>>) -> Vec<Match> {
    let mut out: Vec<Match> = Vec::new();
    let mut seen: Vec<String> = Vec::new();

    for list in sources {
        for m in list {
            let key = if !m.map_guid.is_empty() {
                m.map_guid.clone()
            } else {
                format!("{}-{}-{}", m.cid, m.match_id, m.time)
            };
            if seen.contains(&key) {
                continue;
            }
            seen.push(key);
            out.push(m);
        }
    }

    out.sort_by(|a, b| {
        a.date.cmp(&b.date).then_with(|| {
            a.secs
                .partial_cmp(&b.secs)
                .unwrap_or(std::cmp::Ordering::Equal)
        })
    });
    for (i, m) in out.iter_mut().enumerate() {
        m.seq = i + 1;
    }
    out
}

// ───────────────────────────── 实验组对比 ─────────────────────────────

#[derive(Debug, Default, Clone, Copy)]
pub struct GroupStat {
    pub n: usize,
    pub wins: usize,
}

impl GroupStat {
    pub fn rate(&self) -> f64 {
        if self.n == 0 {
            0.0
        } else {
            self.wins as f64 / self.n as f64
        }
    }
}

/// S 组（is_supai=true）与其余真人的胜率对比。
///
/// 统计单元是「玩家·局」：某局中每个真人选手记 1 个观测，结果取其所在阵营的胜负。
#[derive(Debug, Default, Clone)]
pub struct SComp {
    pub s: GroupStat,
    pub non_s: GroupStat,
    /// 参与统计的真人局数
    pub games: usize,
    pub z: f64,
    pub p: f64,
}

pub fn s_vs_non_s(matches: &[Match]) -> SComp {
    let mut c = SComp::default();
    for m in matches {
        let win = match m.win {
            Some(w) => w,
            None => continue,
        };
        // 只看真人局：人机局的结果由 AI 决定，会稀释实验组差异
        if m.is_ai_game() {
            continue;
        }
        c.games += 1;
        for p in m.allies.iter().chain(m.enemies.iter()) {
            if p.is_robot {
                continue;
            }
            let bucket = if p.is_supai == Some(true) {
                &mut c.s
            } else {
                &mut c.non_s
            };
            bucket.n += 1;
            if win {
                bucket.wins += 1;
            }
        }
    }
    (c.z, c.p) = two_prop_z(c.s.wins, c.s.n, c.non_s.wins, c.non_s.n);
    c
}

/// 双比例 z 检验（合并方差），返回 (z, 双侧 p)。
///
/// 注意：同一局内多名玩家共享胜负，观测并不独立，p 值会偏乐观，仅作方向性参考。
fn two_prop_z(x1: usize, n1: usize, x2: usize, n2: usize) -> (f64, f64) {
    if n1 == 0 || n2 == 0 {
        return (0.0, 1.0);
    }
    let p1 = x1 as f64 / n1 as f64;
    let p2 = x2 as f64 / n2 as f64;
    let p = (x1 + x2) as f64 / (n1 + n2) as f64;
    let se = (p * (1.0 - p) * (1.0 / n1 as f64 + 1.0 / n2 as f64)).sqrt();
    if se <= f64::EPSILON {
        return (0.0, 1.0);
    }
    let z = (p1 - p2) / se;
    let p_value = 2.0 * (1.0 - norm_cdf(z.abs()));
    (z, p_value)
}

fn norm_cdf(x: f64) -> f64 {
    0.5 * (1.0 + erf(x / std::f64::consts::SQRT_2))
}

/// Abramowitz & Stegun 7.1.26 近似
fn erf(x: f64) -> f64 {
    let sign = if x < 0.0 { -1.0 } else { 1.0 };
    let x = x.abs();
    let a1 = 0.254829592;
    let a2 = -0.284496736;
    let a3 = 1.421413741;
    let a4 = -1.453152027;
    let a5 = 1.061405429;
    let p = 0.3275911;
    let t = 1.0 / (1.0 + p * x);
    let y = 1.0 - (((((a5 * t + a4) * t) + a3) * t + a2) * t + a1) * t * (-x * x).exp();
    sign * y
}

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

/// 取某人在某局的数据（找不到返回 None）
pub fn me_in<'a>(m: &'a Match, target: &str) -> Option<&'a Player> {
    m.allies
        .iter()
        .chain(m.enemies.iter())
        .find(|p| p.guid == target)
}

/// 个人在某局的定位统计（我 / 队均 / 敌均 / 全桌均 / 敌最弱）
pub struct Position {
    pub mine: Option<f64>,
    pub team: Option<f64>,
    pub enemy: Option<f64>,
    pub table: Option<f64>,
    pub enemy_min: Option<f64>,
}

pub fn position(m: &Match, target: &str, f: fn(&Player) -> Option<f64>) -> Position {
    let mine = me_in(m, target).and_then(f).filter(|v| *v > 0.0);
    let team = mean(&collect(&m.allies, f));
    let enemy = mean(&collect(&m.enemies, f));
    let mut all: Vec<f64> = collect(&m.allies, f);
    all.extend(collect(&m.enemies, f));
    let table = mean(&all);
    let enemy_min = m
        .enemies
        .iter()
        .filter_map(f)
        .filter(|v| *v > 0.0)
        .fold(f64::INFINITY, f64::min);
    Position {
        mine,
        team,
        enemy,
        table,
        enemy_min: if enemy_min.is_finite() {
            Some(enemy_min)
        } else {
            None
        },
    }
}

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

/// 某个玩家（非人机）在其他局里的出场统计
#[derive(Debug, Clone, Default)]
pub struct Encounter {
    pub guid: String,
    pub name: String,
    pub games: usize,
    pub as_ally: usize,
    pub as_enemy: usize,
    pub wins: usize,
    pub last_seen: String,
}

/// 跨局统计：除「我」之外的其他真人，谁反复出现（队友/对手各几次、所在阵营胜率）
pub fn encounters(matches: &[Match], my_guid: &str, limit: usize) -> Vec<Encounter> {
    let mut map: BTreeMap<String, Encounter> = BTreeMap::new();

    for m in matches {
        let win = m.win;
        let date = if m.date.is_empty() {
            String::new()
        } else {
            m.date.clone()
        };
        for (is_ally, group) in [(true, &m.allies), (false, &m.enemies)] {
            for p in group.iter() {
                if p.is_robot || p.guid == my_guid {
                    continue;
                }
                let e = map.entry(p.guid.clone()).or_insert_with(|| Encounter {
                    guid: p.guid.clone(),
                    name: p.name.clone(),
                    ..Default::default()
                });
                e.name = p.name.clone();
                e.games += 1;
                if is_ally {
                    e.as_ally += 1;
                } else {
                    e.as_enemy += 1;
                }
                if win == Some(true) {
                    e.wins += 1;
                }
                if date > e.last_seen {
                    e.last_seen = date.clone();
                }
            }
        }
    }

    let mut v: Vec<Encounter> = map.into_values().collect();
    v.sort_by(|a, b| {
        b.games
            .cmp(&a.games)
            .then_with(|| a.name.cmp(&b.name))
            .then_with(|| a.guid.cmp(&b.guid))
    });
    v.truncate(limit);
    v
}
