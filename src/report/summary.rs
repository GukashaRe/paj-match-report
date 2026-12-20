//! 全局汇总：对局总览、总体统计、真人/人机分组、实验分组分布、玩家列表。
//!
//! 统计口径见 README「关键口径」：人机与 0 分不参与均值；
//! `PlayerMetric` 是「显示名 + 取数函数」的指标描述，`MatchFilter` 用于按局筛选。

use super::{short_date, MatchFilter, PlayerMetric};
use crate::model::*;
use crate::render::*;
use crate::util::*;

pub fn render_overview(matches: &[Match], color: bool) -> String {
    let mut rows: Vec<Vec<String>> = Vec::new();
    for m in matches {
        let am = mean(&collect(&m.allies, |p| p.match_score));
        let em = mean(&collect(&m.enemies, |p| p.match_score));
        let ae = mean(&collect(&m.allies, |p| p.model_rank_elo));
        let ee = mean(&collect(&m.enemies, |p| p.model_rank_elo));

        let d = |a: Option<f64>, b: Option<f64>| -> String {
            match (a, b) {
                (Some(a), Some(b)) => fmt_signed(a - b),
                _ => "—".to_string(),
            }
        };

        let when = if m.date.is_empty() {
            m.time.clone()
        } else {
            format!("{} {}", short_date(&m.date), m.time)
        };
        rows.push(vec![
            m.seq.to_string(),
            when,
            m.duration_secs.map(fmt_dur).unwrap_or_else(|| "—".into()),
            match m.win {
                Some(true) => "胜".into(),
                Some(false) => "负".into(),
                None => "—".into(),
            },
            fmt_num_opt(am),
            fmt_num_opt(em),
            d(am, em),
            fmt_num_opt(ae),
            fmt_num_opt(ee),
            d(ae, ee),
            {
                let enemy_min = m
                    .enemies
                    .iter()
                    .filter_map(|p| p.elo())
                    .fold(f64::INFINITY, f64::min);
                let mine = m.allies.iter().find(|p| p.is_me).and_then(|p| p.elo());
                match (enemy_min.is_finite(), mine) {
                    (true, Some(mine)) => {
                        if mine >= enemy_min {
                            format!("{:.0} ✓", enemy_min)
                        } else {
                            format!("{:.0}", enemy_min)
                        }
                    }
                    (true, None) => format!("{:.0}", enemy_min),
                    _ if m.is_ai_game() => "AI".to_string(),
                    _ => "—".to_string(),
                }
            },
            if m.net.count == 0 {
                "0".to_string()
            } else {
                format!("{} 次", m.net.count)
            },
        ]);
    }

    let t = build_table(
        vec![
            "局".into(),
            "开始".into(),
            "时长".into(),
            "结果".into(),
            "我方匹配分".into(),
            "敌方匹配分".into(),
            "Δ".into(),
            "我方隐藏分".into(),
            "敌方隐藏分".into(),
            "Δ".into(),
            "敌方最弱".into(),
            "卡顿".into(),
        ],
        rows,
        &[
            Align::Right,
            Align::Left,
            Align::Right,
            Align::Center,
            Align::Right,
            Align::Right,
            Align::Right,
            Align::Right,
            Align::Right,
            Align::Right,
            Align::Right,
            Align::Right,
        ],
    );
    tint(t, color)
}

/// 真人局 / 人机局 分组统计
pub fn render_groups(matches: &[Match], color: bool) -> String {
    let delta = |m: &Match, f: fn(&Player) -> Option<f64>| -> Option<f64> {
        let a = mean(&collect(&m.allies, f))?;
        let e = mean(&collect(&m.enemies, f))?;
        Some(a - e)
    };

    let groups: [MatchFilter; 3] = [
        ("真人局", |m| !m.is_ai_game()),
        ("人机局", |m| m.is_ai_game()),
        ("合计", |_| true),
    ];

    let mut rows: Vec<Vec<String>> = Vec::new();
    for (label, pick) in groups {
        let set: Vec<&Match> = matches.iter().filter(|m| pick(m)).collect();
        if set.is_empty() {
            continue;
        }
        let w = set.iter().filter(|m| m.win == Some(true)).count();
        let l = set.iter().filter(|m| m.win == Some(false)).count();
        let rate = if w + l > 0 {
            w as f64 / (w + l) as f64 * 100.0
        } else {
            0.0
        };

        let em: Vec<f64> = set
            .iter()
            .filter_map(|m| delta(m, |p| p.model_rank_elo))
            .collect();
        let mm: Vec<f64> = set
            .iter()
            .filter_map(|m| delta(m, |p| p.match_score))
            .collect();
        let stuck: f64 = set.iter().map(|m| m.net.count as f64).sum::<f64>() / set.len() as f64;
        let dur: f64 = set.iter().filter_map(|m| m.duration_secs).sum::<f64>() / set.len() as f64;

        rows.push(vec![
            label.to_string(),
            format!("{} 局", set.len()),
            format!("{w} 胜 {l} 负"),
            format!("{:.0}%", rate),
            mean(&em).map(fmt_signed).unwrap_or_else(|| "—".into()),
            mean(&mm).map(fmt_signed).unwrap_or_else(|| "—".into()),
            format!("{:.0} 次", stuck),
            fmt_dur(dur),
        ]);
    }

    let t = build_table(
        vec![
            "分组".into(),
            "局数".into(),
            "战绩".into(),
            "胜率".into(),
            "平均隐藏分Δ".into(),
            "平均匹配分Δ".into(),
            "平均卡顿".into(),
            "平均时长".into(),
        ],
        rows,
        &[
            Align::Left,
            Align::Right,
            Align::Center,
            Align::Right,
            Align::Right,
            Align::Right,
            Align::Right,
            Align::Right,
        ],
    );
    tint(t, color)
}

/// 实验分组分布：谁被塞进了哪个 A/B 实验组
pub fn render_exp_stats(matches: &[Match], color: bool) -> String {
    #[derive(Clone, Copy)]
    enum Dim {
        Supai,
        Lose3,
        Huiliu,
        Proto(i64),
        FixedAi(i64),
    }

    let dims: Vec<(&str, &str, Dim)> = vec![
        ("S", "is_supai=True（supai 实验组）", Dim::Supai),
        ("L", "xingming_ai_3lose_prob>0（连败补偿组）", Dim::Lose3),
        ("H", "is_in_huiliu_180=True（回流）", Dim::Huiliu),
        ("P1", "fuli_proto_exp=1", Dim::Proto(1)),
        ("P2", "fuli_proto_exp=2", Dim::Proto(2)),
        ("P3", "fuli_proto_exp=3", Dim::Proto(3)),
        ("F1", "fixed_ai_faction=1（AI 固定阵营）", Dim::FixedAi(1)),
    ];

    let hit = |p: &Player, d: Dim| -> bool {
        if p.is_robot {
            return false;
        }
        match d {
            Dim::Supai => p.is_supai == Some(true),
            Dim::Lose3 => p.lose3_prob > 0.0,
            Dim::Huiliu => p.huiliu == Some(true),
            Dim::Proto(n) => p.proto_group == Some(n),
            Dim::FixedAi(n) => p.fixed_ai_faction == Some(n),
        }
    };

    let mut rows: Vec<Vec<String>> = Vec::new();
    for (tag, desc, d) in dims {
        let mut total = 0usize;
        let mut ally = 0usize;
        let mut enemy = 0usize;
        let mut me = 0usize;
        for m in matches {
            for p in m.allies.iter() {
                if hit(p, d) {
                    total += 1;
                    ally += 1;
                    if p.is_me {
                        me += 1;
                    }
                }
            }
            for p in m.enemies.iter() {
                if hit(p, d) {
                    total += 1;
                    enemy += 1;
                }
            }
        }
        if total == 0 {
            continue;
        }
        rows.push(vec![
            tag.to_string(),
            desc.to_string(),
            total.to_string(),
            ally.to_string(),
            enemy.to_string(),
            if me > 0 {
                format!("{me} 局")
            } else {
                "—".into()
            },
        ]);
    }

    let player_total: usize = matches
        .iter()
        .map(|m| {
            m.allies
                .iter()
                .chain(m.enemies.iter())
                .filter(|p| !p.is_robot)
                .count()
        })
        .sum();

    let t = build_table(
        vec![
            "标记".into(),
            "含义".into(),
            "人次".into(),
            "我方".into(),
            "敌方".into(),
            "含我".into(),
        ],
        rows,
        &[
            Align::Center,
            Align::Left,
            Align::Right,
            Align::Right,
            Align::Right,
            Align::Right,
        ],
    );
    format!(
        "{}\n{}",
        tint(t, color),
        paint(
            &format!("  真人样本合计 {player_total} 人次（4 局 × 10 人中的真人部分）"),
            Style::Dim,
            color
        )
    )
}

pub fn render_summary(matches: &[Match], color: bool) -> String {
    let total = matches.len();
    let wins = matches.iter().filter(|m| m.win == Some(true)).count();
    let losses = matches.iter().filter(|m| m.win == Some(false)).count();
    let human_games: Vec<&Match> = matches.iter().filter(|m| !m.is_ai_game()).collect();
    let ai_games: Vec<&Match> = matches.iter().filter(|m| m.is_ai_game()).collect();

    let avg = |ms: &[&Match], ally: bool, f: fn(&Player) -> Option<f64>| -> Option<f64> {
        let vals: Vec<f64> = ms
            .iter()
            .filter_map(|m| mean(&collect(if ally { &m.allies } else { &m.enemies }, f)))
            .collect();
        mean(&vals)
    };

    let mut rows: Vec<Vec<String>> = Vec::new();
    rows.push(vec!["对局总数".into(), format!("{total} 局")]);
    rows.push(vec![
        "战绩".into(),
        format!(
            "{wins} 胜 {} 负（胜率 {:.0}%）",
            losses,
            if total > 0 {
                wins as f64 / total as f64 * 100.0
            } else {
                0.0
            }
        ),
    ]);
    if !human_games.is_empty() {
        let w = human_games.iter().filter(|m| m.win == Some(true)).count();
        rows.push(vec![
            "真人局".into(),
            format!(
                "{} 局　{w} 胜 {} 负",
                human_games.len(),
                human_games.len() - w
            ),
        ]);
    }
    if !ai_games.is_empty() {
        let w = ai_games.iter().filter(|m| m.win == Some(true)).count();
        rows.push(vec![
            "人机局".into(),
            format!("{} 局　{w} 胜 {} 负", ai_games.len(), ai_games.len() - w),
        ]);
    }

    let total_stuck: usize = matches.iter().map(|m| m.net.count).sum();
    let total_ms: f64 = matches.iter().map(|m| m.net.total_ms).sum();
    rows.push(vec![
        "KCP 卡顿合计".into(),
        format!("{total_stuck} 次　累计 {:.1} 秒", total_ms / 1000.0),
    ]);

    if let Some(w) = matches.iter().max_by(|a, b| {
        a.net
            .total_ms
            .partial_cmp(&b.net.total_ms)
            .unwrap_or(std::cmp::Ordering::Equal)
    }) {
        if w.net.count > 0 {
            rows.push(vec![
                "最差网络局".into(),
                format!(
                    "第 {} 局（{} 次 / {:.1} 秒 / RTT 峰值 {:.0}ms）",
                    w.seq,
                    w.net.count,
                    w.net.total_ms / 1000.0,
                    w.net.rtt_max
                ),
            ]);
        }
    }

    let waits: Vec<f64> = matches.iter().filter_map(|m| m.match_wait_secs).collect();
    if !waits.is_empty() {
        rows.push(vec![
            "平均匹配等待".to_string(),
            format!(
                "{:.0} 秒（最快 {:.0}s / 最慢 {:.0}s）",
                mean(&waits).unwrap_or(0.0),
                waits.iter().cloned().fold(f64::INFINITY, f64::min),
                waits.iter().cloned().fold(f64::NEG_INFINITY, f64::max)
            ),
        ]);
    }
    let total_conns: usize = matches.iter().map(|m| m.connects.len()).sum();
    rows.push(vec![
        "建链/重连次数".into(),
        format!("{total_conns} 次（含重连）"),
    ]);

    let pairs: [PlayerMetric; 3] = [
        ("匹配分", |p| p.match_score),
        ("隐藏分", |p| p.model_rank_elo),
        ("段位分", |p| p.rank_score),
    ];
    for (label, f) in pairs {
        let all: Vec<&Match> = matches.iter().collect();
        let a = avg(&all, true, f);
        let e = avg(&all, false, f);
        if let (Some(a), Some(e)) = (a, e) {
            rows.push(vec![
                format!("平均{label}（我方/敌方）"),
                format!("{:.1} / {:.1}　（Δ {}）", a, e, fmt_signed(a - e)),
            ]);
        }
    }

    let t = build_table(
        vec!["统计项".into(), "数值".into()],
        rows,
        &[Align::Left, Align::Left],
    );
    tint(t, color)
}

/// `--list-players`：列出本场日志出现过的所有玩家
pub fn render_players_list(cands: &[crate::selection::Candidate], color: bool) -> String {
    let mut rows: Vec<Vec<String>> = Vec::new();
    for c in cands {
        rows.push(vec![
            c.guid.clone(),
            c.name.clone(),
            format!("{} 局", c.games),
            if c.is_robot {
                "人机".to_string()
            } else {
                "真人".to_string()
            },
        ]);
    }
    let t = build_table(
        vec!["guid".into(), "昵称".into(), "出场".into(), "类型".into()],
        rows,
        &[Align::Left, Align::Left, Align::Right, Align::Center],
    );
    tint(t, color)
}
