//! 「我」的解析与切换。
//!
//! * [`resolve_me`]：按 guid 精确 → 昵称精确 → 昵称包含（须唯一）找到目标 guid；
//!   失败返回带候选列表的错误文本。
//! * [`apply_me`]：按 guid 重新标记每局玩家的 `is_me`（支持多人日志里切换分析对象）。
//! * [`all_players`] / [`me_label`]：`--list-players` 与报表头部「分析对象」用。

use std::collections::BTreeMap;

use crate::model::Match;

/// 一名在本场日志里出现过的玩家（跨局聚合）。
#[derive(Debug, Clone)]
pub struct Candidate {
    pub guid: String,
    pub name: String,
    /// 出现在几局里
    pub games: usize,
    /// 是否人机
    pub is_robot: bool,
}

/// 汇总所有出现过的玩家，按出场局数降序（同数按名字排序，结果稳定）。
pub fn all_players(matches: &[Match]) -> Vec<Candidate> {
    let mut map: BTreeMap<String, Candidate> = BTreeMap::new();
    for m in matches {
        for p in m.allies.iter().chain(m.enemies.iter()) {
            let e = map.entry(p.guid.clone()).or_insert_with(|| Candidate {
                guid: p.guid.clone(),
                name: p.name.clone(),
                games: 0,
                is_robot: p.is_robot,
            });
            e.games += 1;
        }
    }
    let mut v: Vec<Candidate> = map.into_values().collect();
    v.sort_by(|a, b| {
        b.games
            .cmp(&a.games)
            .then_with(|| a.name.cmp(&b.name))
            .then_with(|| a.guid.cmp(&b.guid))
    });
    v
}

/// 把 `spec`（guid 或昵称）解析成具体 guid。
///
/// 匹配优先级：guid 精确 → 昵称精确（须唯一）→ 昵称包含（须唯一）。
/// 失败时返回可直接展示给用户的错误信息（含候选列表）。
pub fn resolve_me(matches: &[Match], spec: &str) -> Result<String, String> {
    let spec = spec.trim();
    if spec.is_empty() {
        return Err("--me 不能为空".to_string());
    }
    let players = all_players(matches);

    // 1) guid 精确
    if let Some(c) = players.iter().find(|c| c.guid.eq_ignore_ascii_case(spec)) {
        return Ok(c.guid.clone());
    }

    // 2) 昵称精确
    let exact: Vec<&Candidate> = players.iter().filter(|c| c.name == spec).collect();
    match exact.len() {
        1 => return Ok(exact[0].guid.clone()),
        n if n > 1 => {
            return Err(format!(
                "昵称「{spec}」匹配到 {n} 名玩家，无法确定，请改用 guid：\n{}",
                format_candidates(&exact)
            ))
        }
        _ => {}
    }

    // 3) 昵称包含（唯一才算）
    let fuzzy: Vec<&Candidate> = players.iter().filter(|c| c.name.contains(spec)).collect();
    match fuzzy.len() {
        1 => Ok(fuzzy[0].guid.clone()),
        0 => Err(format!(
            "找不到玩家「{spec}」。可用 --list-players 查看全部候选，示例：\n{}",
            format_candidates(&players.iter().take(8).collect::<Vec<_>>())
        )),
        n => Err(format!(
            "「{spec}」模糊匹配到 {n} 名玩家，请写得更完整或改用 guid：\n{}",
            format_candidates(&fuzzy)
        )),
    }
}

fn format_candidates(list: &[&Candidate]) -> String {
    let mut s = String::new();
    for c in list {
        s.push_str(&format!(
            "  {}  {}（{} 局{}）\n",
            c.guid,
            c.name,
            c.games,
            if c.is_robot { "，人机" } else { "" }
        ));
    }
    s
}

/// 把 matches 里所有玩家的 `is_me` 重置为「guid == target」。
///
/// 返回被标记的局数，方便调用方提示「该玩家只出现了 2/4 局」。
pub fn apply_me(matches: &mut [Match], target: &str) -> usize {
    let mut hit = 0usize;
    for m in matches.iter_mut() {
        let mut in_this = false;
        for p in m.allies.iter_mut().chain(m.enemies.iter_mut()) {
            p.is_me = p.guid == target;
            if p.is_me {
                in_this = true;
            }
        }
        if in_this {
            hit += 1;
        }
    }
    hit
}

/// 取「我」的昵称（找不到时退回 guid 前 8 位）。
pub fn me_label(matches: &[Match], target: &str) -> String {
    for m in matches {
        for p in m.allies.iter().chain(m.enemies.iter()) {
            if p.guid == target {
                return format!("{}（{}）", p.name, &target[..target.len().min(8)]);
            }
        }
    }
    target.to_string()
}
