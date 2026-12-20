//! 跨局 / 跨文件的群体统计（纯函数，不涉及渲染）。
//!
//! # 结构
//! * [`merge_matches`] —— 多文件合并：按 `map_guid` 去重、按（日期, 时刻）排序、重编序号
//! * [`compare`]    —— S 组 vs 非 S 组胜率 + 双比例 z 检验
//! * [`freeze`]     —— 隐藏分「连续不变」区间检测
//! * [`trends`]     —— 按天/按批分桶的趋势 + sparkline 迷你图
//! * [`position`]   —— 单局内「我 vs 队均 / 敌均 / 全桌 / 敌最弱」
//! * [`daily`]      —— 每日汇总
//! * [`encounters`] —— 跨局反复出现的真人
//!
//! # 约定
//! * 统计单元、是否排除人机与 0 分，都在各函数内部固定，调用方不再处理；
//! * `me` 由调用方传入 guid；需要玩家对象时用 [`me_in`]。

use crate::model::{Match, Player};

mod compare;
mod daily;
mod encounters;
mod freeze;
mod position;
mod trends;

pub use compare::*;
pub use daily::*;
pub use encounters::*;
pub use freeze::*;
pub use position::*;
pub use trends::*;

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

/// 取某人在某局的数据（找不到返回 None）
pub fn me_in<'a>(m: &'a Match, target: &str) -> Option<&'a Player> {
    m.allies
        .iter()
        .chain(m.enemies.iter())
        .find(|p| p.guid == target)
}
