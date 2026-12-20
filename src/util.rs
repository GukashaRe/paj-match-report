//! 通用小工具：格式化与取数。
//!
//! * 数字：`fmt_num`（0 → `—`）、`fmt_num_opt`、`fmt_signed`（带正负号）；
//! * 均值：`collect` 过滤掉人机与 0 分，`mean` 求平均——**所有报表均值都走这两个函数**；
//! * 字段提取：`num_after` / `word_after` 从日志行里取「key 后第一个数字/词」，
//!   `extract_after` 取标记后的子串（`logparse/scan.rs` 大量使用）。

use crate::model::Player;

// ───────────────────────────── 小工具 ─────────────────────────────

pub fn hms_to_secs(t: &str) -> Option<f64> {
    let mut it = t.split(':');
    let h: f64 = it.next()?.parse().ok()?;
    let m: f64 = it.next()?.parse().ok()?;
    let s: f64 = it.next()?.parse().ok()?;
    Some(h * 3600.0 + m * 60.0 + s)
}

pub fn fmt_dur(secs: f64) -> String {
    let total = secs.max(0.0).round() as i64;
    format!("{:02}:{:02}", total / 60, total % 60)
}

pub fn fmt_num(v: Option<f64>) -> String {
    match v {
        None => "—".to_string(),
        Some(n) => {
            if n == 0.0 {
                "—".to_string()
            } else if n.fract().abs() < 1e-9 {
                format!("{}", n as i64)
            } else {
                format!("{:.1}", n)
            }
        }
    }
}

pub fn fmt_num_opt(v: Option<f64>) -> String {
    match v {
        None => "—".to_string(),
        Some(n) if n.fract().abs() < 1e-9 => format!("{}", n as i64),
        Some(n) => format!("{:.1}", n),
    }
}

pub fn fmt_signed(v: f64) -> String {
    if v.fract().abs() < 1e-9 {
        format!("{:+}", v as i64)
    } else {
        format!("{:+.1}", v)
    }
}

pub fn mean(vals: &[f64]) -> Option<f64> {
    if vals.is_empty() {
        None
    } else {
        Some(vals.iter().sum::<f64>() / vals.len() as f64)
    }
}

pub fn collect(players: &[Player], f: impl Fn(&Player) -> Option<f64>) -> Vec<f64> {
    players
        .iter()
        .filter(|p| p.rated())
        .filter_map(f)
        .filter(|v| *v != 0.0)
        .collect()
}

/// 取 `key` 之后的第一个数字，例如 `num_after(line, "avg=")`
pub fn num_after(s: &str, key: &str) -> Option<f64> {
    let i = s.find(key)? + key.len();
    let rest = s[i..].trim_start_matches([' ', '=']);
    let end = rest
        .find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-' || c == 'e' || c == 'E'))
        .unwrap_or(rest.len());
    rest[..end].parse().ok()
}

/// 取 `key` 之后到下一个分隔符为止的文本
pub fn word_after(s: &str, key: &str, stops: &[char]) -> Option<String> {
    let i = s.find(key)? + key.len();
    let rest = s[i..].trim_start_matches([' ', '=']);
    let end = rest
        .find(|c: char| stops.contains(&c))
        .unwrap_or(rest.len());
    let w = rest[..end].trim().to_string();
    if w.is_empty() {
        None
    } else {
        Some(w)
    }
}

pub fn extract_after<'a>(line: &'a str, marker: &str) -> Option<&'a str> {
    line.find(marker).map(|i| &line[i + marker.len()..])
}
