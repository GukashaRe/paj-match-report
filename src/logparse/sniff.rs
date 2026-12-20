//! 内容嗅探：只按文件内容判断是不是平安京客户端日志，不看扩展名。
//!
//! 判定规则：5 个强特征任一命中，或 6 个弱特征命中 >= 2 个。
//! 只看文件头 `SNIFF_BYTES`（64KB）；前 4KB 含 NUL 的二进制直接排除。

/// 嗅探时读取的头部字节数
pub const SNIFF_BYTES: usize = 64 * 1024;

/// 嗅探结果
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Sniff {
    /// 内容看起来是平安京客户端日志
    pub is_log: bool,
    /// 头部就出现了对局记录（优先选它）
    pub has_combat: bool,
}

/// 强特征：任一命中即可判定是游戏日志
const STRONG_MARKERS: [&str; 5] = [
    "CombatGameStart",
    "SwitchToLoaderContextTask",
    "[CLIENT] Change Work Dir",
    "asiocore",
    "Netease/moba",
];

/// 弱特征：需要命中至少 2 个
const WEAK_MARKERS: [&str; 6] = [
    "[SCRIPT]",
    "[DEVICE]",
    "player_combat_logic",
    "[BigLittleUtils]",
    "com.netease.moba",
    "device model is",
];

/// 只按内容判断是不是平安京客户端日志，**完全不看文件名/扩展名**。
pub fn looks_like_game_log(head: &str) -> bool {
    if STRONG_MARKERS.iter().any(|m| head.contains(m)) {
        return true;
    }
    WEAK_MARKERS.iter().filter(|m| head.contains(*m)).count() >= 2
}

/// 对一段文本头部做嗅探
pub fn sniff_text(head: &str) -> Sniff {
    Sniff {
        is_log: looks_like_game_log(head),
        has_combat: head.contains("CombatGameStart"),
    }
}

/// 读取文件头做嗅探；二进制（前 4KB 含 NUL）直接判为非日志。
pub fn sniff_file(path: &std::path::Path) -> Sniff {
    use std::io::Read;

    let mut f = match std::fs::File::open(path) {
        Ok(f) => f,
        Err(_) => return Sniff::default(),
    };
    let mut buf = vec![0u8; SNIFF_BYTES];
    let n = match f.read(&mut buf) {
        Ok(n) => n,
        Err(_) => return Sniff::default(),
    };
    buf.truncate(n);
    if buf.iter().take(4096).any(|b| *b == 0) {
        return Sniff::default();
    }
    sniff_text(&String::from_utf8_lossy(&buf))
}
