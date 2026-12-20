//! 报表：每局档案 / 明细 / 对比，以及全局统计表。

use crate::aggregate::*;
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

pub fn render_servers(matches: &[Match], color: bool) -> String {
    let mut rows: Vec<Vec<String>> = Vec::new();
    for m in matches {
        let conn = m
            .primary_conn()
            .map(|c| c.to.clone())
            .unwrap_or_else(|| "—".into());
        let mut targets: Vec<String> = Vec::new();
        for c in m.connects.iter() {
            if !targets.contains(&c.to) {
                targets.push(c.to.clone());
            }
        }
        let when = if m.date.is_empty() {
            m.time.clone()
        } else {
            format!("{} {}", short_date(&m.date), m.time)
        };
        rows.push(vec![
            m.seq.to_string(),
            when,
            m.cid.clone(),
            format!("{}:{}", m.battle_ip, m.gate_port),
            m.subid.clone(),
            conn,
            targets.len().to_string(),
            if m.net.count == 0 {
                "0".to_string()
            } else {
                format!("{} 次/{:.0}s", m.net.count, m.net.total_ms / 1000.0)
            },
            if m.net.rtt_n == 0 {
                "—".to_string()
            } else if m.net.rtt_max >= 200.0 {
                format!("{:.0}ms ⚠", m.net.rtt_max)
            } else {
                format!("{:.0}ms", m.net.rtt_max)
            },
        ]);
    }

    let t = build_table(
        vec![
            "局".into(),
            "时刻".into(),
            "cid".into(),
            "战斗服 IP:端口".into(),
            "subid".into(),
            "实际建链".into(),
            "目标数".into(),
            "卡顿".into(),
            "RTT峰值".into(),
        ],
        rows,
        &[
            Align::Right,
            Align::Left,
            Align::Left,
            Align::Left,
            Align::Right,
            Align::Left,
            Align::Right,
            Align::Right,
            Align::Right,
        ],
    );
    tint(t, color)
}

pub fn render_connections(conns: &[Conn], matches: &[Match], color: bool) -> String {
    let mut sorted: Vec<&Conn> = conns.iter().collect();
    sorted.sort_by(|a, b| {
        a.date
            .cmp(&b.date)
            .then_with(|| a.secs.partial_cmp(&b.secs).unwrap())
    });

    let mut rows: Vec<Vec<String>> = Vec::new();
    for c in sorted {
        let owner = matches
            .iter()
            .find(|m| {
                // 多文件合并后必须同时比较日期，否则不同天的同一时刻会互相污染
                let same_day = c.date.is_empty() || m.date.is_empty() || c.date == m.date;
                let end = m.over_time_secs.map(|o| o + 15.0).unwrap_or(m.end_secs);
                same_day && c.secs >= m.secs - 1.0 && c.secs < end
            })
            .map(|m| format!("第 {} 局", m.seq))
            .unwrap_or_else(|| "大厅/登录".to_string());

        let is_battle = matches
            .iter()
            .any(|m| c.to == format!("{}:{}", m.battle_ip, m.gate_port));
        let is_relay = matches
            .iter()
            .any(|m| m.nat_map.iter().any(|(_, v)| *v == c.to));

        let kind = if c.from == "重连请求" {
            "重连请求"
        } else if is_battle {
            "战斗服"
        } else if is_relay {
            "中继节点"
        } else {
            "大厅/网关"
        };

        let when = if c.date.is_empty() {
            c.time.clone()
        } else {
            format!("{} {}", short_date(&c.date), c.time)
        };
        rows.push(vec![
            when,
            format!("{} → {}", c.from, c.to),
            kind.to_string(),
            owner,
        ]);
    }

    let t = build_table(
        vec![
            "时刻".into(),
            "我方 → 目标".into(),
            "类型".into(),
            "归属".into(),
        ],
        rows,
        &[Align::Left, Align::Left, Align::Left, Align::Left],
    );
    tint(t, color)
}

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

/// 2026-12-10 -> 12-10
fn short_date(d: &str) -> &str {
    if d.len() >= 10 {
        &d[5..]
    } else {
        d
    }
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

/// 指标选择器：(显示名, 从玩家取数值)
type PlayerMetric = (&'static str, fn(&Player) -> Option<f64>);
/// 局筛选器：(显示名, 判定函数)
type MatchFilter = (&'static str, fn(&Match) -> bool);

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

fn palette_note(text: &str, color: bool) -> String {
    paint(text, Style::Dim, color)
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
