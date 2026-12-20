//! paj-match-report —— 《决战！平安京》对局日志「敌我数据 + 网络档案」命令行入口。
//!
//! 解析逻辑在 `logparse`，群体统计在 `aggregate`，渲染在 `render`/`report`，
//! 「我」的解析在 `selection`。本文件只负责参数与流程。

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

use paj_match_report::{aggregate, discover, logparse, report, selection};

fn usage() -> String {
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

fn fail(msg: &str, code: u8) -> ExitCode {
    eprintln!("错误：{msg}");
    ExitCode::from(code)
}

fn find_default_log() -> Option<PathBuf> {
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

fn read_log(path: &Path) -> Result<String, String> {
    let raw = fs::read(path).map_err(|e| format!("读取 {} 失败：{e}", path.display()))?;
    let s = String::from_utf8_lossy(&raw).to_string();
    Ok(s.strip_prefix('\u{feff}')
        .map(|x| x.to_string())
        .unwrap_or(s))
}

fn main() -> ExitCode {
    // 先收集成 Vec，便于 --merge 吃掉多个文件后继续解析剩余选项
    let argv: Vec<String> = env::args().skip(1).collect();
    let mut files: Vec<PathBuf> = Vec::new();
    let mut color = env::var("NO_COLOR").is_err();
    let mut want_me: Option<String> = None;
    let mut list_players = false;
    let mut brief = false;
    let mut dirs: Vec<PathBuf> = Vec::new();
    let mut depth: usize = 2;

    let mut i = 0usize;
    while i < argv.len() {
        let arg = argv[i].as_str();
        match arg {
            "-h" | "--help" => {
                println!("{}", usage());
                return ExitCode::SUCCESS;
            }
            "-V" | "--version" => {
                println!("paj-match-report {}", env!("CARGO_PKG_VERSION"));
                return ExitCode::SUCCESS;
            }
            "--no-color" => color = false,
            "-b" | "--brief" => brief = true,
            "-l" | "--list-players" => list_players = true,
            "--me" => {
                i += 1;
                match argv.get(i) {
                    Some(v) => want_me = Some(v.clone()),
                    None => return fail("--me 需要一个昵称或 guid", 2),
                }
            }
            "-f" | "--file" => {
                i += 1;
                match argv.get(i) {
                    Some(p) => files.push(PathBuf::from(p)),
                    None => return fail("--file 需要一个路径", 2),
                }
            }
            "-H" | "--history" | "-d" | "--dir" | "--scan" => {
                i += 1;
                match argv.get(i) {
                    Some(p) => dirs.push(PathBuf::from(p)),
                    None => return fail("--scan / --history 需要一个目录", 2),
                }
            }
            "--depth" => {
                i += 1;
                match argv.get(i).and_then(|v| v.parse::<usize>().ok()) {
                    Some(d) if (1..=16).contains(&d) => depth = d,
                    _ => return fail("--depth 需要 1–16 之间的整数", 2),
                }
            }
            "--merge" => {
                // 吃掉后续所有「非选项」参数；遇到 -x 就停下，交回主循环
                i += 1;
                while i < argv.len() && !argv[i].starts_with('-') {
                    files.push(PathBuf::from(&argv[i]));
                    i += 1;
                }
                continue;
            }
            other if other.starts_with('-') => {
                eprintln!("错误：未知选项 {other}\n\n{}", usage());
                return ExitCode::from(2);
            }
            other => files.push(PathBuf::from(other)),
        }
        i += 1;
    }

    // ── 目录批量扫描（扫不动的跳过，不中断）──
    let mut scan_summary: Option<report::ScanSummary> = None;
    if !dirs.is_empty() {
        let opts = discover::ScanOptions {
            depth,
            ..Default::default()
        };
        let outcome = discover::scan_dirs(&dirs, &opts);
        if outcome.files.is_empty() {
            return fail(
                &format!(
                    "扫描了 {} 个目录，没找到任何日志（跳过 {} 个非日志文件、{} 个异常项）",
                    outcome.dirs,
                    outcome.not_log,
                    outcome.skipped.len()
                ),
                1,
            );
        }
        eprintln!(
            "扫描 {} 个目录：命中 {} 个日志，跳过 {} 个非日志文件、{} 个异常项",
            outcome.dirs,
            outcome.files.len(),
            outcome.not_log,
            outcome.skipped.len()
        );
        files.extend(outcome.files.iter().cloned());
        scan_summary = Some(report::ScanSummary {
            dirs: outcome.dirs,
            depth,
            files: outcome.files.len(),
            visited: outcome.visited,
            not_log: outcome.not_log,
            skipped: outcome
                .skipped
                .iter()
                .map(|s| format!("{}（{}）", s.path.display(), s.reason))
                .collect(),
        });
    }
    if files.is_empty() {
        match find_default_log() {
            Some(p) => files.push(p),
            None => {
                return fail(
                    "当前目录下没找到可用日志，请用 --file / --merge / --history 指定",
                    1,
                )
            }
        }
    }

    // ── 逐个解析 ──
    let started = Instant::now();
    let mut total_lines = 0usize;
    let mut total_bytes = 0usize;
    let mut per_file: Vec<Vec<paj_match_report::model::Match>> = Vec::new();
    let mut conns = Vec::new();
    let mut problems: Vec<String> = Vec::new();

    // 超过 512MB 的「日志」基本不是本工具的目标文件，直接拒绝，避免把内存吃满
    const MAX_BYTES: u64 = 512 * 1024 * 1024;

    for path in &files {
        if let Ok(meta) = fs::metadata(path) {
            if meta.len() > MAX_BYTES {
                problems.push(format!(
                    "{} 有 {:.1} GB，超过 512MB 上限，已跳过",
                    path.display(),
                    meta.len() as f64 / 1024.0 / 1024.0 / 1024.0
                ));
                continue;
            }
        }

        let text = match read_log(path) {
            Ok(t) => t,
            Err(e) => return fail(&e, 1),
        };
        if text.trim().is_empty() {
            problems.push(format!("{} 是空文件，已跳过", path.display()));
            continue;
        }

        // 内容嗅探：不依赖扩展名；不像日志也给个提示，但不阻止解析（格式可能变过）
        let head = text
            .get(..logparse::SNIFF_BYTES.min(text.len()))
            .unwrap_or(&text);
        let sn = logparse::sniff_text(head);
        if !sn.is_log {
            eprintln!(
                "提示：{} 的内容不太像平安京客户端日志，仍会尝试解析。",
                path.display()
            );
        }
        total_lines += text.lines().count();
        total_bytes += text.len();

        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("log.txt")
            .to_string();
        let mut scan = logparse::scan_text(&text, &name);
        if scan.matches.is_empty() {
            problems.push(format!("{name} 里没有对局记录，已跳过"));
        }
        for p in scan.problems.drain(..) {
            problems.push(format!("{name}: {p}"));
        }
        conns.extend(scan.conns);
        per_file.push(scan.matches);
    }

    let file_count = per_file.len();
    let matches = aggregate::merge_matches(per_file);

    if matches.is_empty() {
        return fail(
            "所有日志里都没有找到 `CombatGameStart` 对局记录（是不是拿错文件了？）",
            1,
        );
    }

    let elapsed_ms = started.elapsed().as_secs_f64() * 1000.0;

    // ── 只列玩家 ──
    if list_players {
        let cands = selection::all_players(&matches);
        println!("{}", report::render_players_list(&cands, color));
        println!(
            "\n共 {} 名玩家，来自 {} 个日志 / {} 局。",
            cands.len(),
            file_count,
            matches.len()
        );
        println!("用 `--me <昵称|guid>` 指定要分析的对象。");
        return ExitCode::SUCCESS;
    }

    // ── 确定「我」 ──
    let me_guid = match &want_me {
        Some(spec) => match selection::resolve_me(&matches, spec) {
            Ok(g) => g,
            Err(e) => {
                eprintln!("错误：{e}");
                return ExitCode::from(2);
            }
        },
        None => matches
            .iter()
            .find(|m| !m.my_guid.is_empty())
            .map(|m| m.my_guid.clone())
            .unwrap_or_default(),
    };

    let mut matches = matches;
    let me_games = if me_guid.is_empty() {
        0
    } else {
        selection::apply_me(&mut matches, &me_guid)
    };

    if me_guid.is_empty() {
        eprintln!("警告：日志里没识别出本机玩家，且未指定 --me，个人视角将留空。");
    } else if me_games == 0 {
        eprintln!("警告：指定的「我」没有出现在任何一局里，个人视角将留空。");
    } else if me_games < matches.len() {
        eprintln!(
            "提示：该玩家只出现在 {}/{} 局，其余局没有「我」的视角。",
            me_games,
            matches.len()
        );
    }

    // ── 群体分析（多文件 / 历史模式才有意义，但冻结检测始终跑）──
    let multi = file_count > 1;
    let s_comp = if multi {
        Some(aggregate::s_vs_non_s(&matches))
    } else {
        None
    };
    let freezes = if me_guid.is_empty() {
        Vec::new()
    } else {
        aggregate::detect_freezes(&matches, &me_guid, 2)
    };
    let trends = if multi && !me_guid.is_empty() {
        aggregate::trends(&matches, &me_guid)
    } else {
        Vec::new()
    };

    let meta = report::Meta {
        file: {
            let first = files[0]
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("log.txt")
                .to_string();
            if file_count > 1 {
                format!("{first} 等")
            } else {
                first
            }
        },
        lines: total_lines,
        bytes: total_bytes,
        elapsed_ms,
        me: if me_guid.is_empty() {
            "（未识别）".to_string()
        } else {
            selection::me_label(&matches, &me_guid)
        },
        me_games,
        total_games: matches.len(),
        merged_files: file_count,
    };

    let daily = if multi {
        aggregate::daily_stats(&matches, &me_guid)
    } else {
        Vec::new()
    };
    let encounters = if me_guid.is_empty() {
        Vec::new()
    } else {
        aggregate::encounters(&matches, &me_guid, 10)
    };

    let extra = report::Extra {
        s_comp,
        freezes,
        trends,
        brief,
        scan: scan_summary,
        daily,
        encounters,
    };

    let out = report::render_full(&matches, &conns, &problems, &meta, &extra, color);
    let cleaned: String = out
        .lines()
        .map(|l| l.trim_end())
        .collect::<Vec<_>>()
        .join("\n");
    println!("{cleaned}");

    ExitCode::SUCCESS
}
