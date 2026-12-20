//! 表格渲染基础设施（与具体业务无关）。
//!
//! * [`build_table`]——tabled 圆角表格 + 自动列宽 + 逐列对齐。**不能用 `Width::wrap`**：
//!   tabled 的折行会按字节截断 CJK，出现 `�`。
//! * [`tint`] / [`paint`]——先按纯文本算宽度，再在渲染结果上按行上色；
//!   ANSI 不参与列宽计算，所以不会错位。[`paint_seg`] 是上色的最小单元。
//! * [`banner`] / [`section`]——报表头部与章节标题。
//!
//! 约定：不要在放进单元格的字符串里自己塞 ANSI 转义，交给 [`tint`]。

use tabled::builder::Builder;
use tabled::settings::object::Columns;
use tabled::settings::Style as TableStyle;
use tabled::settings::{Alignment, Modify, Padding};

// ───────────────────────────── 颜色 / 样式 ─────────────────────────────

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Style {
    Title,
    Header,
    Rule,
    Win,
    Lose,
    Dim,
    Warn,
    Key,
}

impl Style {
    pub fn code(self) -> Option<&'static str> {
        Some(match self {
            Style::Title => "1;38;5;51",
            Style::Header => "1;38;5;45",
            Style::Rule => "38;5;240",
            Style::Win => "1;38;5;46",
            Style::Lose => "1;38;5;196",
            Style::Dim => "38;5;245",
            Style::Warn => "1;38;5;214",
            Style::Key => "38;5;111",
        })
    }
}

pub fn paint(text: &str, style: Style, color: bool) -> String {
    match (color, style.code()) {
        (true, Some(c)) => format!("\x1b[{}m{}\x1b[0m", c, text),
        _ => text.to_string(),
    }
}

// ───────────────────────────── 宽字符处理 ─────────────────────────────

pub fn char_width(c: char) -> usize {
    let u = c as u32;
    if u == 0 {
        return 0;
    }
    if (0x0300..=0x036F).contains(&u) || (0xFE00..=0xFE0F).contains(&u) || u == 0x200D {
        return 0;
    }
    let wide = u >= 0x1100
        && (u <= 0x115F
            || u == 0x2329
            || u == 0x232A
            || ((0x2E80..=0xA4CF).contains(&u) && u != 0x303F)
            || (0xAC00..=0xD7A3).contains(&u)
            || (0xF900..=0xFAFF).contains(&u)
            || (0xFE10..=0xFE19).contains(&u)
            || (0xFE30..=0xFE6F).contains(&u)
            || (0xFF00..=0xFF60).contains(&u)
            || (0xFFE0..=0xFFE6).contains(&u)
            || (0x1F300..=0x1F64F).contains(&u)
            || (0x1F900..=0x1F9FF).contains(&u)
            || (0x20000..=0x3FFFD).contains(&u));
    if wide {
        2
    } else {
        1
    }
}

pub fn disp_width(s: &str) -> usize {
    s.chars().map(char_width).sum()
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Left,
    Right,
    Center,
}

pub fn pad(s: &str, width: usize, align: Align) -> String {
    let w = disp_width(s);
    if w >= width {
        return s.to_string();
    }
    let gap = width - w;
    match align {
        Align::Left => format!("{}{}", s, " ".repeat(gap)),
        Align::Right => format!("{}{}", " ".repeat(gap), s),
        Align::Center => {
            let l = gap / 2;
            format!("{}{}{}", " ".repeat(l), s, " ".repeat(gap - l))
        }
    }
}

// ───────────────────────────── 表格构建（tabled） ─────────────────────────────

const C_ALLY: &str = "\x1b[1;38;5;42m";
const C_ENEMY: &str = "\x1b[1;38;5;203m";
const C_AI: &str = "\x1b[38;5;179m";
const C_GOOD: &str = "\x1b[38;5;42m";
const C_BAD: &str = "\x1b[38;5;203m";
const C_RESET: &str = "\x1b[0m";

/// 统一表格风格：rounded 边框、左右各 1 空格 padding、按宽度自动换行、逐列对齐。
pub fn build_table(headers: Vec<String>, rows: Vec<Vec<String>>, aligns: &[Align]) -> String {
    let mut b = Builder::default();
    b.push_record(headers);
    for r in rows {
        b.push_record(r);
    }
    let mut t = b.build();
    t.with(TableStyle::rounded());
    t.with(Padding::new(1, 1, 0, 0));
    for (i, a) in aligns.iter().enumerate() {
        let al = match a {
            Align::Left => Alignment::left(),
            Align::Right => Alignment::right(),
            Align::Center => Alignment::center(),
        };
        t.with(Modify::new(Columns::one(i)).with(al));
    }
    // 不启用 Width::wrap：tabled 的折行会把 CJK 按字节截断（出现 �），
    // 表格宽度交给内容自适应，过窄终端请重定向到文件查看。
    t.to_string()
}

/// 给单个单元格上色：保留原有左右空白，只给正文包 ANSI，不影响对齐。
pub fn paint_seg(seg: &str, row_tone: Option<&str>) -> String {
    let trimmed = seg.trim();
    if trimmed.is_empty() {
        return seg.to_string();
    }
    let start = seg.len() - seg.trim_start().len();
    let end = seg.trim_end().len();
    let lead = &seg[..start];
    let body = &seg[start..end];
    let trail = &seg[end..];

    let delta = if body.len() > 1
        && (body.starts_with('+') || body.starts_with('-'))
        && body
            .chars()
            .nth(1)
            .map(|c| c.is_ascii_digit())
            .unwrap_or(false)
    {
        Some(if body.starts_with('+') { C_GOOD } else { C_BAD })
    } else {
        None
    };

    match delta.or(row_tone) {
        Some(code) => format!("{lead}{code}{body}{C_RESET}{trail}"),
        None => seg.to_string(),
    }
}

/// 渲染后再上色：我方行绿、敌方行红、人机行黄、Δ 值按其正负着色。
pub fn tint(text: String, color: bool) -> String {
    if !color {
        return text;
    }
    let mut out = String::new();
    for (li, line) in text.lines().enumerate() {
        if li > 0 {
            out.push('\n');
        }
        if !line.contains('│') {
            out.push_str(line);
            continue;
        }
        let parts: Vec<&str> = line.split('│').collect();
        let first = parts.get(1).map(|s| s.trim()).unwrap_or("");
        let is_body_row = !first.is_empty() && first.chars().all(|c| c.is_ascii_digit());
        let faction = parts.get(2).map(|s| s.trim()).unwrap_or("");
        let kind = parts.get(4).map(|s| s.trim()).unwrap_or("");

        let tone = if kind == "人机" {
            Some(C_AI)
        } else if is_body_row && faction == "我方" {
            Some(C_ALLY)
        } else if is_body_row && faction == "敌方" {
            Some(C_ENEMY)
        } else {
            None
        };

        for (k, p) in parts.iter().enumerate() {
            if k > 0 {
                out.push('│');
            }
            out.push_str(&paint_seg(p, tone));
        }
    }
    out
}

pub fn banner(title: &str, subtitle: &str, color: bool) -> String {
    let width = 78usize
        .max(disp_width(title) + 4)
        .max(disp_width(subtitle) + 4);
    let mut out = String::new();
    out.push_str(&paint(
        &format!("╔{}╗", "═".repeat(width)),
        Style::Rule,
        color,
    ));
    out.push('\n');
    out.push_str(&paint("║", Style::Rule, color));
    out.push_str(&paint(
        &pad(&format!("  {title}"), width, Align::Left),
        Style::Title,
        color,
    ));
    out.push_str(&paint("║", Style::Rule, color));
    out.push('\n');
    if !subtitle.is_empty() {
        out.push_str(&paint("║", Style::Rule, color));
        out.push_str(&paint(
            &pad(&format!("  {subtitle}"), width, Align::Left),
            Style::Dim,
            color,
        ));
        out.push_str(&paint("║", Style::Rule, color));
        out.push('\n');
    }
    out.push_str(&paint(
        &format!("╚{}╝", "═".repeat(width)),
        Style::Rule,
        color,
    ));
    out.push('\n');
    out
}

pub fn section(title: &str, color: bool) -> String {
    format!("{}\n", paint(&format!("▍{title}"), Style::Header, color))
}
