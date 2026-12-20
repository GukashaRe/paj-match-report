//! Python 字面量解析器（日志里是 `{'k': 'v'}`，不是 JSON）。
//!
//! 入口 [`parse_literal`]：把一段 Python 字面量解析成 [`Val`]。
//! 支持 dict/list、单双引号字符串、整数/浮点、`True/False/None`、`\uXXXX` 转义、
//! 以及整数键（例如 `{1: True}`）；解析在遇到不认识的字符时返回 `Err`，不会 panic。

// ───────────────────────────── Python 字面量解析 ─────────────────────────────

#[derive(Debug, Clone, PartialEq)]
pub enum Val {
    Str(String),
    Num(f64),
    Bool(bool),
    Null,
    List(Vec<Val>),
    Dict(Vec<(String, Val)>),
}

impl Val {
    pub fn get(&self, key: &str) -> Option<&Val> {
        match self {
            Val::Dict(items) => items.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Val::Str(s) => Some(s),
            _ => None,
        }
    }

    pub fn as_num(&self) -> Option<f64> {
        match self {
            Val::Num(n) => Some(*n),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Val::Bool(b) => Some(*b),
            _ => None,
        }
    }

    pub fn as_list(&self) -> Option<&[Val]> {
        match self {
            Val::List(v) => Some(v),
            _ => None,
        }
    }

    pub fn key_string(&self) -> String {
        match self {
            Val::Str(s) => s.clone(),
            Val::Num(n) => {
                if n.fract() == 0.0 {
                    format!("{}", *n as i64)
                } else {
                    format!("{}", n)
                }
            }
            Val::Bool(b) => format!("{}", b),
            Val::Null => "None".to_string(),
            _ => String::new(),
        }
    }

    pub fn str_or(&self, key: &str, default: &str) -> String {
        self.get(key)
            .and_then(|v| v.as_str())
            .unwrap_or(default)
            .to_string()
    }

    pub fn num_or(&self, key: &str) -> Option<f64> {
        self.get(key).and_then(|v| v.as_num())
    }

    pub fn bool_or(&self, key: &str, default: bool) -> bool {
        self.get(key).and_then(|v| v.as_bool()).unwrap_or(default)
    }
}

pub struct Parser<'a> {
    pub s: &'a [u8],
    pub i: usize,
}

impl<'a> Parser<'a> {
    pub fn new(text: &'a str) -> Self {
        Self {
            s: text.as_bytes(),
            i: 0,
        }
    }

    pub fn peek(&self) -> Option<u8> {
        self.s.get(self.i).copied()
    }

    pub fn bump(&mut self) {
        self.i += 1;
    }

    pub fn skip_ws(&mut self) {
        while let Some(c) = self.peek() {
            if c == b' ' || c == b'\t' || c == b'\r' || c == b'\n' {
                self.bump();
            } else {
                break;
            }
        }
    }

    pub fn parse(&mut self) -> Result<Val, String> {
        self.skip_ws();
        match self.peek() {
            Some(b'{') => self.parse_dict(),
            Some(b'[') => self.parse_list(),
            Some(b'\'') | Some(b'"') => Ok(Val::Str(self.parse_string()?)),
            Some(c) if c == b'-' || c == b'+' || c.is_ascii_digit() => self.parse_number(),
            Some(_) => self.parse_word(),
            None => Err("意外的输入结束".to_string()),
        }
    }

    pub fn parse_string(&mut self) -> Result<String, String> {
        let quote = self.peek().ok_or("字符串缺少引号")?;
        self.bump();
        let mut out = String::new();
        loop {
            let c = self.peek().ok_or("字符串未闭合")?;
            self.bump();
            if c == quote {
                return Ok(out);
            }
            if c == b'\\' {
                let e = self.peek().ok_or("转义未闭合")?;
                self.bump();
                match e {
                    b'n' => out.push('\n'),
                    b't' => out.push('\t'),
                    b'r' => out.push('\r'),
                    b'u' => {
                        let mut code = 0u32;
                        for _ in 0..4 {
                            let h = self.peek().ok_or("\\u 转义不完整")?;
                            self.bump();
                            let d = (h as char).to_digit(16).ok_or("\\u 转义非法")?;
                            code = code * 16 + d;
                        }
                        if let Some(ch) = char::from_u32(code) {
                            out.push(ch);
                        }
                    }
                    other => out.push(other as char),
                }
            } else if c < 0x80 {
                out.push(c as char);
            } else {
                self.i -= 1;
                let rest = &self.s[self.i..];
                let valid_len = utf8_char_len(rest[0]);
                if self.i + valid_len > self.s.len() {
                    return Err("UTF-8 截断".to_string());
                }
                let chunk = std::str::from_utf8(&rest[..valid_len])
                    .map_err(|_| "UTF-8 非法".to_string())?;
                out.push_str(chunk);
                self.i += valid_len;
            }
        }
    }

    pub fn parse_number(&mut self) -> Result<Val, String> {
        let start = self.i;
        if let Some(b'+') | Some(b'-') = self.peek() {
            self.bump();
        }
        while let Some(c) = self.peek() {
            if c.is_ascii_digit() || c == b'.' || c == b'e' || c == b'E' || c == b'+' || c == b'-' {
                self.bump();
            } else {
                break;
            }
        }
        let text = std::str::from_utf8(&self.s[start..self.i]).map_err(|_| "数字非法")?;
        text.parse::<f64>()
            .map(Val::Num)
            .map_err(|_| format!("无法解析数字: {text}"))
    }

    pub fn parse_word(&mut self) -> Result<Val, String> {
        let start = self.i;
        while let Some(c) = self.peek() {
            if c.is_ascii_alphanumeric() || c == b'_' || c == b'-' {
                self.bump();
            } else {
                break;
            }
        }
        let w = std::str::from_utf8(&self.s[start..self.i]).map_err(|_| "标识符非法")?;
        Ok(match w {
            "True" | "true" => Val::Bool(true),
            "False" | "false" => Val::Bool(false),
            "None" | "null" | "nil" => Val::Null,
            "" => return Err("出现空标识符".to_string()),
            other => Val::Str(other.to_string()),
        })
    }

    pub fn parse_list(&mut self) -> Result<Val, String> {
        self.bump();
        let mut items = Vec::new();
        loop {
            self.skip_ws();
            match self.peek() {
                Some(b']') => {
                    self.bump();
                    return Ok(Val::List(items));
                }
                None => return Err("列表未闭合".to_string()),
                _ => {
                    items.push(self.parse()?);
                    self.skip_ws();
                    if let Some(b',') = self.peek() {
                        self.bump();
                    }
                }
            }
        }
    }

    pub fn parse_dict(&mut self) -> Result<Val, String> {
        self.bump();
        let mut items = Vec::new();
        loop {
            self.skip_ws();
            match self.peek() {
                Some(b'}') => {
                    self.bump();
                    return Ok(Val::Dict(items));
                }
                None => return Err("字典未闭合".to_string()),
                _ => {
                    let key = self.parse()?.key_string();
                    self.skip_ws();
                    if let Some(b':') = self.peek() {
                        self.bump();
                    } else {
                        return Err(format!("字典键 {key} 后缺少冒号"));
                    }
                    let value = self.parse()?;
                    items.push((key, value));
                    self.skip_ws();
                    if let Some(b',') = self.peek() {
                        self.bump();
                    }
                }
            }
        }
    }
}

pub fn utf8_char_len(first: u8) -> usize {
    if first < 0x80 {
        1
    } else if first >> 5 == 0b110 {
        2
    } else if first >> 4 == 0b1110 {
        3
    } else if first >> 3 == 0b11110 {
        4
    } else {
        1
    }
}

/// 便捷入口：解析日志里的一整段 Python 字面量。
pub fn parse_literal(text: &str) -> Result<Val, String> {
    Parser::new(text).parse()
}
