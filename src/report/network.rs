//! 网络视角：战斗服务器一览表、全部连接清单。
//!
//! * 战斗服务器一览：每局 cid / 战斗服 IP:端口 / subid / 实际建链目标 / 卡顿 / RTT 峰值。
//! * 连接清单：把客户端每一次 `async_connect` / 重连请求按时间列出来，并标注归属
//!   （第几局，或「大厅/登录」）。归属判定同时比较**日期 + 秒数**，多天合并不会串。

use super::short_date;
use crate::model::*;
use crate::render::*;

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
