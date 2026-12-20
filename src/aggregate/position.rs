//! 个人定位：我在本局相对于队均 / 敌均 / 全桌 / 敌最弱的位置。

use super::me_in;
use crate::model::{Match, Player};
use crate::util::{collect, mean};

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
