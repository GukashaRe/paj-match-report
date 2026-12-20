//! 玩家相遇：跨局反复出现的真人（队友/对手次数、所在阵营胜率）。

use std::collections::BTreeMap;

use crate::model::Match;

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
