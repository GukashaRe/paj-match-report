//! S 组（is_supai）vs 非 S 组胜率对比，双比例 z 检验。
//! 注意：同一局内玩家共享胜负，观测不独立，p 值偏乐观。

use crate::model::Match;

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
