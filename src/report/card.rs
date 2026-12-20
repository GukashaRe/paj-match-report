//! 每局区块：服务器/环境档案卡、10 人明细表、车队明细表、个人定位表。
//!
//! 入口：[`render_match`] 把一局拼成完整区块；三个子块
//! [`render_server_card`] / [`render_squads`] / [`render_position`] 也可单独复用。
//! 星级提示：`▶` 标记的是 `Player::is_me` 的当前分析对象。

use super::PlayerMetric;
use crate::aggregate::{position, Position};
use crate::model::*;
use crate::render::*;
use crate::util::*;

// ───────────────────────────── 报表渲染 ─────────────────────────────

pub fn render_server_card(m: &Match, color: bool) -> String {
    // 短值两列并排，长值独占一行 —— 比四列表格窄得多，也不会把表格撑爆
    let mut short: Vec<(&str, String)> = Vec::new();
    let mut long: Vec<(&str, String)> = Vec::new();

    short.push(("战斗服", format!("{}:{}", m.battle_ip, m.gate_port)));
    short.push(("cid", m.cid.clone()));
    short.push(("实例名", m.server_name.clone()));
    short.push(("subid", m.subid.clone()));
    short.push(("地图", format!("{}（match_id {}）", m.map_name, m.match_id)));
    short.push((
        "阵营",
        format!(
            "#{}（this_faction={}）",
            m.ally_faction,
            m.this_faction
                .map(|f| f.to_string())
                .unwrap_or_else(|| "—".into())
        ),
    ));
    short.push((
        "开局",
        format!(
            "{}（{}）",
            m.time,
            if m.is_ai_game() {
                "人机局"
            } else {
                "真人局"
            }
        ),
    ));
    short.push((
        "结束",
        format!(
            "{}　时长 {}",
            m.over_time.clone().unwrap_or_else(|| "—".into()),
            m.duration_secs.map(fmt_dur).unwrap_or_else(|| "—".into())
        ),
    ));
    short.push((
        "加载耗时",
        m.load_secs
            .map(|x| format!("{:.1} s", x))
            .unwrap_or_else(|| "—".into()),
    ));
    short.push((
        "英雄 / Ban",
        format!(
            "{} / {}",
            m.hero_id.clone().unwrap_or_else(|| "—".into()),
            if m.bans.is_empty() {
                "—".to_string()
            } else {
                m.bans.join(",")
            }
        ),
    ));

    let net = &m.net;
    short.push((
        "KCP 卡顿",
        if net.count == 0 {
            "无".to_string()
        } else {
            format!(
                "{} 次 / {:.1}s / 最长 {:.1}s",
                net.count,
                net.total_ms / 1000.0,
                net.max_ms / 1000.0
            )
        },
    ));
    short.push((
        "RTT",
        if net.rtt_n == 0 {
            "—".to_string()
        } else {
            format!("{:.0}/{:.0}ms", net.rtt_sum / net.rtt_n as f64, net.rtt_max)
        },
    ));
    short.push((
        "加载 FPS",
        m.fps
            .as_ref()
            .map(|f| {
                format!(
                    "avg {:.0} / med {:.0} / jank {:.1}% / freeze {:.1}% / 最差 {:.0}ms",
                    f.avg, f.med, f.jank, f.freeze, f.longest
                )
            })
            .unwrap_or_else(|| "—".into()),
    ));
    short.push((
        "热状态",
        m.thermal_max
            .map(|t| format!("{} 级", t))
            .unwrap_or_else(|| "—".into()),
    ));
    short.push((
        "信号/快捷语",
        format!(
            "{} / {}",
            m.signals
                .map(|x| x.to_string())
                .unwrap_or_else(|| "—".into()),
            if m.quick_chat.is_empty() {
                "—".to_string()
            } else {
                m.quick_chat
                    .iter()
                    .map(|(k, v)| format!("{k}×{v}"))
                    .collect::<Vec<_>>()
                    .join(" ")
            }
        ),
    ));
    short.push((
        "投降投票",
        match m.surrender_max_votes {
            Some(v) if m.surrender_rounds > 0 => {
                format!("{} 轮（最高 {} 票）", m.surrender_rounds, v)
            }
            Some(v) => format!("0 轮（对手最高 {} 票）", v),
            None => format!("{} 轮", m.surrender_rounds),
        },
    ));
    short.push((
        "匹配等待",
        match m.match_wait_secs {
            Some(w) => format!("{:.0} s　取消 {} 次", w, m.match_cancels),
            None => "—".to_string(),
        },
    ));
    short.push((
        "打字发言",
        if m.type_msgs == 0 {
            "—".to_string()
        } else {
            format!("{} 条 / {} 字", m.type_msgs, m.type_chars)
        },
    ));

    let squads = squad_letters(m);
    let ally_squads: Vec<char> = squads
        .iter()
        .filter(|(g, _)| m.allies.iter().any(|p| &p.group_guid == g))
        .map(|(_, c)| *c)
        .collect();
    let enemy_squads: Vec<char> = squads
        .iter()
        .filter(|(g, _)| !m.allies.iter().any(|p| &p.group_guid == g))
        .map(|(_, c)| *c)
        .collect();
    let fmt_squads = |v: &Vec<char>| -> String {
        if v.is_empty() {
            "0 组".to_string()
        } else {
            format!(
                "{} 组（{}）",
                v.len(),
                v.iter().map(|c| c.to_string()).collect::<Vec<_>>().join("")
            )
        }
    };
    short.push((
        "双人车",
        format!(
            "我方 {} / 敌方 {}",
            fmt_squads(&ally_squads),
            fmt_squads(&enemy_squads)
        ),
    ));
    short.push((
        "客户端",
        format!(
            "{}　KCP={}　{}",
            if m.local_ip.is_empty() {
                "—".to_string()
            } else {
                m.local_ip.clone()
            },
            m.use_kcp,
            if m.network.is_empty() {
                "—".to_string()
            } else {
                m.network.clone()
            }
        ),
    ));

    // 长值：独占一行
    match m.primary_conn() {
        Some(c) => {
            let mut seen: Vec<String> = Vec::new();
            for cc in m.connects.iter() {
                if !seen.contains(&cc.to) {
                    seen.push(cc.to.clone());
                }
            }
            long.push((
                "实际建链",
                if seen.len() > 1 {
                    format!(
                        "{} @ {}　（切换 {} 次：{}）",
                        c.to,
                        c.time,
                        seen.len() - 1,
                        seen.join(" → ")
                    )
                } else {
                    format!("{} @ {}", c.to, c.time)
                },
            ));
        }
        None => long.push(("实际建链", "—".to_string())),
    }
    long.push((
        "重连目标",
        if m.reconnect_targets.is_empty() {
            "无".to_string()
        } else {
            m.reconnect_targets
                .iter()
                .map(|c| format!("{}@{}", c.to, c.time))
                .collect::<Vec<_>>()
                .join("　")
        },
    ));
    long.push(("角色 GUID", m.my_guid.clone()));
    long.push((
        "断连",
        if m.close_reasons.is_empty() {
            format!("无异常（正常断开 {} 次）", m.close_normal)
        } else {
            format!(
                "{}　（正常 {} 次）",
                m.close_reasons.join(" / "),
                m.close_normal
            )
        },
    ));
    let relays: Vec<String> = m
        .nat_map
        .iter()
        .filter(|(k, v)| k.starts_with("0_10") && v.matches(':').count() == 1)
        .map(|(k, v)| format!("{} {}", k.replace("0_10_", "节点"), v))
        .collect();
    if !relays.is_empty() {
        long.push(("中继节点", relays.join("　")));
    }

    let kw = short
        .iter()
        .chain(long.iter())
        .map(|(k, _)| disp_width(k))
        .max()
        .unwrap_or(0);
    let vw = short.iter().map(|(_, v)| disp_width(v)).max().unwrap_or(0);

    let mut out = String::new();
    let mut i = 0;
    while i < short.len() {
        let (k1, v1) = &short[i];
        out.push_str(&paint(
            &format!("  {}", pad(k1, kw, Align::Left)),
            Style::Key,
            color,
        ));
        out.push_str("  ");
        if i + 1 < short.len() {
            out.push_str(&paint(&pad(v1, vw, Align::Left), Style::Dim, color));
        } else {
            out.push_str(&paint(v1, Style::Dim, color));
        }
        if i + 1 < short.len() {
            let (k2, v2) = &short[i + 1];
            out.push_str("   ");
            out.push_str(&paint(&pad(k2, kw, Align::Left), Style::Key, color));
            out.push_str("  ");
            out.push_str(&paint(v2, Style::Dim, color));
        }
        out.push('\n');
        i += 2;
    }
    for (k, v) in long.iter() {
        out.push_str(&paint(
            &format!("  {}", pad(k, kw, Align::Left)),
            Style::Key,
            color,
        ));
        out.push_str("  ");
        out.push_str(&paint(v, Style::Dim, color));
        out.push('\n');
    }
    out
}

/// 找出本局出现 ≥2 次（非空、真人）的 group_guid，按出现顺序编号 A/B/C
pub fn squad_letters(m: &Match) -> Vec<(String, char)> {
    let mut ids: Vec<String> = Vec::new();
    for p in m.allies.iter().chain(m.enemies.iter()) {
        if !p.is_robot && !p.group_guid.is_empty() && !ids.contains(&p.group_guid) {
            ids.push(p.group_guid.clone());
        }
    }
    let count_of = |g: &str| {
        m.allies
            .iter()
            .chain(m.enemies.iter())
            .filter(|p| !p.is_robot && p.group_guid == g)
            .count()
    };
    ids.into_iter()
        .filter(|g| count_of(g) >= 2)
        .enumerate()
        .map(|(i, g)| (g, (b'A' + i as u8) as char))
        .collect()
}

pub fn render_match(m: &Match, color: bool) -> String {
    let mut out = String::new();

    let result_txt = match m.win {
        Some(true) => paint("胜", Style::Win, color),
        Some(false) => paint("负", Style::Lose, color),
        None => paint("—", Style::Dim, color),
    };
    let dur = m
        .duration_secs
        .map(fmt_dur)
        .unwrap_or_else(|| "—".to_string());
    let hero = m.hero_id.clone().unwrap_or_else(|| "—".to_string());

    out.push_str(&paint(
        &format!(
            "第 {} 局　{}　{}　[{}] 　结果 {} 　时长 {} 　英雄 {}",
            m.seq, m.time, m.map_name, m.cid, result_txt, dur, hero
        ),
        Style::Title,
        color,
    ));
    out.push('\n');
    out.push_str(&paint(
        &format!(
            "战斗服 {}:{} 　{} 　subid {}",
            m.battle_ip, m.gate_port, m.server_name, m.subid
        ),
        Style::Dim,
        color,
    ));
    out.push('\n');

    out.push_str(&paint("▶ 服务器 / 环境档案", Style::Key, color));
    out.push('\n');
    out.push_str(&render_server_card(m, color));
    out.push('\n');

    // ── 组队标记：同一 group_guid（非空、真人）出现 ≥2 次 = 双排/车队 ──
    let squad_ids = squad_letters(m);

    let squad_of = |p: &Player| -> String {
        if p.is_robot || p.group_guid.is_empty() {
            return "—".to_string();
        }
        match squad_ids.iter().find(|(g, _)| *g == p.group_guid) {
            Some((_, c)) => c.to_string(),
            None => "—".to_string(),
        }
    };

    // 10 人明细
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut idx = 0usize;
    for (label, group) in [("我方", &m.allies), ("敌方", &m.enemies)] {
        for (pi, p) in group.iter().enumerate() {
            idx += 1;
            let name = if p.is_me {
                format!("▶{}·{}", pi + 1, p.name)
            } else {
                format!("{}·{}", pi + 1, p.name)
            };
            rows.push(vec![
                idx.to_string(),
                label.to_string(),
                name,
                if p.is_robot {
                    "人机".into()
                } else {
                    "真人".into()
                },
                squad_of(p),
                p.exp_tags(),
                fmt_num(p.rank_level),
                fmt_num(p.rank_score),
                fmt_num(p.match_score),
                fmt_num(p.model_rank_elo),
                fmt_num(p.amended_score),
            ]);
        }
    }

    let t = build_table(
        vec![
            "#".into(),
            "阵营".into(),
            "玩家".into(),
            "类型".into(),
            "组队".into(),
            "实验".into(),
            "段位".into(),
            "段位分".into(),
            "匹配分".into(),
            "隐藏分".into(),
            "修正分".into(),
        ],
        rows,
        &[
            Align::Right,
            Align::Center,
            Align::Left,
            Align::Center,
            Align::Center,
            Align::Center,
            Align::Right,
            Align::Right,
            Align::Right,
            Align::Right,
            Align::Right,
        ],
    );
    out.push_str(&tint(t, color));
    out.push('\n');

    // 车队明细（只有存在双排/车队时才显示）
    let squads_block = render_squads(m, color);
    if !squads_block.is_empty() {
        out.push_str(&paint("▶ 车队明细", Style::Key, color));
        out.push('\n');
        out.push_str(&squads_block);
        out.push('\n');
    }

    // 敌我对比
    let metrics: [PlayerMetric; 3] = [
        ("匹配分", |p| p.match_score),
        ("隐藏分", |p| p.model_rank_elo),
        ("段位分", |p| p.rank_score),
    ];

    let mut rows: Vec<Vec<String>> = Vec::new();
    for (label, f) in metrics {
        let a = mean(&collect(&m.allies, f));
        let e = mean(&collect(&m.enemies, f));
        let (diff, who) = match (a, e) {
            (Some(a), Some(e)) => {
                let d = a - e;
                (
                    fmt_signed(d),
                    if d > 0.0 {
                        "我方".to_string()
                    } else if d < 0.0 {
                        "敌方".to_string()
                    } else {
                        "持平".to_string()
                    },
                )
            }
            _ => ("—".to_string(), "—".to_string()),
        };
        rows.push(vec![
            label.to_string(),
            fmt_num_opt(a),
            fmt_num_opt(e),
            diff,
            who,
        ]);
    }

    // ── 个人视角：我在队里算什么水平、敌方最弱有多弱 ──
    if let Some(me) = m.allies.iter().find(|p| p.is_me) {
        let mine = me.elo();
        let team = mean(&collect(&m.allies, |p| p.model_rank_elo));
        if let (Some(mine), Some(team)) = (mine, team) {
            let d = mine - team;
            rows.push(vec![
                "我 vs 队均".to_string(),
                format!("我 {:.0}", mine),
                format!("队均 {:.0}", team),
                fmt_signed(d),
                if d < 0.0 {
                    "我低于队均（被拖）".to_string()
                } else if d > 0.0 {
                    "我高于队均（拖分）".to_string()
                } else {
                    "与队均持平".to_string()
                },
            ]);
        }
        let enemy_min = m
            .enemies
            .iter()
            .filter_map(|p| p.elo())
            .fold(f64::INFINITY, f64::min);
        if let Some(mine) = mine {
            if enemy_min.is_finite() {
                let d = mine - enemy_min;
                rows.push(vec![
                    "我 vs 敌方最弱".to_string(),
                    format!("我 {:.0}", mine),
                    format!("敌最弱 {:.0}", enemy_min),
                    fmt_signed(d),
                    if d >= 0.0 {
                        "我不弱于敌方最弱".to_string()
                    } else {
                        "我低于敌方最弱".to_string()
                    },
                ]);
            }
        }
    }

    let ally_ai = m.allies.iter().filter(|p| p.is_robot).count();
    let enemy_ai = m.enemies.iter().filter(|p| p.is_robot).count();
    rows.push(vec![
        "人机数".to_string(),
        format!("{}/{}", ally_ai, m.allies.len()),
        format!("{}/{}", enemy_ai, m.enemies.len()),
        "—".to_string(),
        if enemy_ai > ally_ai {
            "敌方".to_string()
        } else if ally_ai > enemy_ai {
            "我方".to_string()
        } else {
            "持平".to_string()
        },
    ]);

    let t = build_table(
        vec![
            "指标".into(),
            "我方均值".into(),
            "敌方均值".into(),
            "差值".into(),
            "说明".into(),
        ],
        rows,
        &[
            Align::Left,
            Align::Right,
            Align::Right,
            Align::Right,
            Align::Center,
        ],
    );
    out.push_str(&tint(t, color));
    out.push('\n');

    // 个人定位：我 vs 我方均 / 敌方均 / 全桌均 / 敌方最弱
    if let Some(me) = m.allies.iter().find(|p| p.is_me) {
        let target = me.guid.clone();
        out.push_str(&paint(
            "▶ 个人定位（我 vs 队伍 / 敌方 / 全桌）",
            Style::Key,
            color,
        ));
        out.push('\n');
        out.push_str(&render_position(m, &target, color));
        out.push('\n');
    }

    out
}

// ───────────────────────────── 车队明细 / 玩家列表 / 完整报表 ─────────────────────────────

/// 车队明细：编号、阵营、人数、成员
pub fn render_squads(m: &Match, color: bool) -> String {
    let squads = squad_letters(m);
    if squads.is_empty() {
        return String::new();
    }

    let mut rows: Vec<Vec<String>> = Vec::new();
    for (g, letter) in &squads {
        let mut allies: Vec<&Player> = Vec::new();
        let mut enemies: Vec<&Player> = Vec::new();
        for p in m.allies.iter() {
            if &p.group_guid == g {
                allies.push(p);
            }
        }
        for p in m.enemies.iter() {
            if &p.group_guid == g {
                enemies.push(p);
            }
        }
        let (side, members) = if !allies.is_empty() {
            ("我方", allies)
        } else {
            ("敌方", enemies)
        };
        rows.push(vec![
            letter.to_string(),
            side.to_string(),
            format!("{} 人", members.len()),
            members
                .iter()
                .map(|p| p.name.clone())
                .collect::<Vec<_>>()
                .join(" + "),
        ]);
    }

    let t = build_table(
        vec!["车队".into(), "阵营".into(), "人数".into(), "成员".into()],
        rows,
        &[Align::Center, Align::Center, Align::Right, Align::Left],
    );
    tint(t, color)
}

pub fn render_position(m: &Match, target: &str, color: bool) -> String {
    let dims: [PlayerMetric; 3] = [
        ("隐藏分", |p| p.model_rank_elo),
        ("匹配分", |p| p.match_score),
        ("段位分", |p| p.rank_score),
    ];
    let pos: Vec<Position> = dims.iter().map(|(_, f)| position(m, target, *f)).collect();

    let val = |v: Option<f64>| {
        v.map(|x| fmt_num_opt(Some(x)))
            .unwrap_or_else(|| "—".into())
    };
    let diff = |a: Option<f64>, b: Option<f64>| match (a, b) {
        (Some(a), Some(b)) => fmt_signed(a - b),
        _ => "—".to_string(),
    };

    let mut rows: Vec<Vec<String>> = Vec::new();
    let labels = [
        "我",
        "我方均",
        "敌方均",
        "全桌均",
        "敌方最弱",
        "我−队均",
        "我−敌均",
        "我−全桌",
        "我−敌最弱",
    ];
    for (ri, label) in labels.iter().enumerate() {
        let mut row = vec![label.to_string()];
        for p in &pos {
            let cell = match ri {
                0 => val(p.mine),
                1 => val(p.team),
                2 => val(p.enemy),
                3 => val(p.table),
                4 => val(p.enemy_min),
                5 => diff(p.mine, p.team),
                6 => diff(p.mine, p.enemy),
                7 => diff(p.mine, p.table),
                _ => diff(p.mine, p.enemy_min),
            };
            row.push(cell);
        }
        rows.push(row);
    }

    let t = build_table(
        vec![
            "维度".into(),
            "隐藏分".into(),
            "匹配分".into(),
            "段位分".into(),
        ],
        rows,
        &[Align::Left, Align::Right, Align::Right, Align::Right],
    );
    tint(t, color)
}
