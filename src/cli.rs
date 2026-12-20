//! 命令行辅助：帮助文本、错误退出、默认日志发现、日志读取。
//!
//! 这些函数只被 `main.rs` 使用，放在二进制 crate 里（不是库的一部分）。
//! 找日志文件的规则：扫当前目录所有普通文件，用 `logparse::sniff_file` 做内容嗅探，
//! 优先选「头部已有对局记录」的文件，其次比大小；完全不看扩展名。

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use paj_match_report::logparse;

pub fn usage() -> String {
    r#"paj-match-report —— 平安京对局日志「敌我数据 + 网络档案 + 群体统计」提取器

用法:
  paj-match-report [选项] [日志文件...]

输入:
  -f, --file <路径>        指定日志（可重复；位置参数同义）
      --merge <f1> <f2>…   合并多个日志做群体分析（可只给 --merge，后面跟文件）
  -d, --scan <目录>        批量扫描目录内所有日志并合并显示（可重复给多个目录）
  -H, --history <目录>     同上（别名，语义偏「历史趋势」）
      --depth <N>          目录扫描递归层数（默认 2，范围 1–16）

分析对象:
      --me <昵称|guid>     「我」是谁；默认用日志里的本机玩家
  -l, --list-players       只列出出现过的玩家（guid / 昵称 / 出场局数）

输出:
  -b, --brief              只输出汇总，不逐局打印明细
      --no-color           关闭 ANSI 颜色（重定向到文件时建议开启）
  -V, --version            显示版本号
  -h, --help               显示本帮助

每局: 服务器档案 + 10 人明细（组队/实验组）+ 车队明细 + 敌我对比 + 个人定位
群体: S 组 vs 非 S 组胜率（含 z 检验）、隐藏分冻结、历史趋势、分组统计、实验分布、总览

示例:
  paj-match-report
  paj-match-report --list-players
  paj-match-report --me "未觉扒鸡开心过"
  paj-match-report --merge a.txt b.txt c.txt --brief
  paj-match-report --history "..\logs" --me 5c31c0104ed3bb9c91b641fe
"#
    .to_string()
}

pub fn fail(msg: &str, code: u8) -> ExitCode {
    eprintln!("错误：{msg}");
    ExitCode::from(code)
}

pub fn find_default_log() -> Option<PathBuf> {
    let dir = env::current_dir().ok()?;
    // (路径, 大小, 头部是否已有对局)
    let mut best: Option<(PathBuf, u64, bool)> = None;
    for entry in fs::read_dir(dir).ok()?.flatten() {
        let p = entry.path();
        if !p.is_file() {
            continue;
        }
        let len = entry.metadata().map(|m| m.len()).unwrap_or(0);
        if len < 64 {
            continue;
        }
        // 只看内容，不看扩展名
        let sn = logparse::sniff_file(&p);
        if !sn.is_log {
            continue;
        }
        let better = match &best {
            None => true,
            Some((_, blen, bcombat)) => (sn.has_combat, len) > (*bcombat, *blen),
        };
        if better {
            best = Some((p, len, sn.has_combat));
        }
    }
    best.map(|(p, _, _)| p)
}

pub fn read_log(path: &Path) -> Result<String, String> {
    let raw = fs::read(path).map_err(|e| format!("读取 {} 失败：{e}", path.display()))?;
    let s = String::from_utf8_lossy(&raw).to_string();
    Ok(s.strip_prefix('\u{feff}')
        .map(|x| x.to_string())
        .unwrap_or(s))
}
