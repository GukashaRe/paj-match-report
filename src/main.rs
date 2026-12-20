//! paj-match-report —— 《决战！平安京》对局日志「敌我数据 + 网络档案」命令行入口。
//!
//! 本文件只做三件事：
//! 1. 解析命令行参数（`--file / --merge / --scan / --history / --me / --brief` 等）；
//! 2. 按参数收集日志文件（目录扫描交给 `discover`，默认发现与读取在 `cli`）；
//! 3. 按固定顺序调用库：`logparse` 解析 → `aggregate` 合并/统计 → `report` 渲染。
//!
//! 业务逻辑都在库 crate（`src/lib.rs` 里声明的那几个模块），改功能时一般不用动这里。

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

use paj_match_report::{aggregate, discover, logparse, report, selection};

mod cli;

use cli::{fail, find_default_log, read_log, usage};

/// 单个日志文件的解析产物。
#[derive(Default)]
struct ParsedFile {
    matches: Vec<paj_match_report::model::Match>,
    conns: Vec<paj_match_report::model::Conn>,
    problems: Vec<String>,
    lines: usize,
    bytes: usize,
    /// 读文件失败（致命，调用方直接退出）
    fatal: Option<String>,
    /// 空文件 / 超过上限：计入告警但不占一个「文件」名额
    skipped: bool,
}

/// 并行解析所有日志文件，结果按 `files` 的原始顺序返回（保证输出确定）。
fn parse_all_files(files: &[PathBuf]) -> Vec<ParsedFile> {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Mutex;

    let n = files.len();
    if n == 0 {
        return Vec::new();
    }
    if n == 1 {
        // 单文件：内部按行分块并行（大文件时自动启用）
        return vec![parse_one_file(&files[0], true)];
    }

    let cores = std::thread::available_parallelism()
        .map(|v| v.get())
        .unwrap_or(1);
    let workers = cores.min(n).clamp(1, 16);
    let next = AtomicUsize::new(0);
    let slots: Vec<Mutex<Option<ParsedFile>>> = (0..n).map(|_| Mutex::new(None)).collect();

    std::thread::scope(|scope| {
        for _ in 0..workers {
            let next = &next;
            let slots = &slots;
            scope.spawn(move || loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                if i >= n {
                    break;
                }
                let r = parse_one_file(&files[i], false);
                *slots[i].lock().unwrap() = Some(r);
            });
        }
    });

    slots
        .into_iter()
        .map(|m| m.into_inner().unwrap().unwrap_or_default())
        .collect()
}

/// 解析单个文件。`allow_inner_parallel` 只给「整个进程只解析这一个文件」时用，
/// 避免多文件并行时再嵌套线程造成过度订阅。
fn parse_one_file(path: &Path, allow_inner_parallel: bool) -> ParsedFile {
    // 超过 512MB 的「日志」基本不是本工具的目标文件，直接拒绝，避免把内存吃满
    const MAX_BYTES: u64 = 512 * 1024 * 1024;

    let mut out = ParsedFile::default();
    if let Ok(meta) = fs::metadata(path) {
        if meta.len() > MAX_BYTES {
            out.problems.push(format!(
                "{} 有 {:.1} GB，超过 512MB 上限，已跳过",
                path.display(),
                meta.len() as f64 / 1024.0 / 1024.0 / 1024.0
            ));
            out.skipped = true;
            return out;
        }
    }

    let text = match read_log(path) {
        Ok(t) => t,
        Err(e) => {
            out.fatal = Some(e);
            return out;
        }
    };
    if text.trim().is_empty() {
        out.problems
            .push(format!("{} 是空文件，已跳过", path.display()));
        out.skipped = true;
        return out;
    }

    // 内容嗅探：不依赖扩展名；不像日志也给个提示，但不阻止解析（格式可能变过）
    let head = text
        .get(..logparse::SNIFF_BYTES.min(text.len()))
        .unwrap_or(&text);
    if !logparse::sniff_text(head).is_log {
        eprintln!(
            "提示：{} 的内容不太像平安京客户端日志，仍会尝试解析。",
            path.display()
        );
    }
    out.lines = text.lines().count();
    out.bytes = text.len();

    let name = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("log.txt")
        .to_string();
    // 单文件 >= 512KB 才值得分块并行；小文件走单线程
    let mut scan = if allow_inner_parallel && text.len() >= 512 * 1024 {
        logparse::scan_text_parallel(&text, &name)
    } else {
        logparse::scan_text(&text, &name)
    };
    if scan.matches.is_empty() {
        out.problems.push(format!("{name} 里没有对局记录，已跳过"));
    }
    for p in scan.problems.drain(..) {
        out.problems.push(format!("{name}: {p}"));
    }
    out.conns = scan.conns;
    out.matches = scan.matches;
    out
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

    // ── 解析全部日志 ──
    // 瓶颈是逐行扫描的 CPU 工作，按情况并行：
    //   * 多个文件 → 文件级并行（动态领取任务，避免大文件拖长尾）；每个文件内部顺序扫描
    //   * 单个文件且足够大 → 文件内部按行分块并行（logparse::scan_text_parallel）
    //   * 结果按文件原始顺序汇总，因此输出与串行版本完全一致
    let started = Instant::now();
    let mut total_lines = 0usize;
    let mut total_bytes = 0usize;
    let mut per_file: Vec<Vec<paj_match_report::model::Match>> = Vec::new();
    let mut conns = Vec::new();
    let mut problems: Vec<String> = Vec::new();

    let parsed = parse_all_files(&files);
    for p in parsed {
        if let Some(e) = p.fatal {
            return fail(&e, 1);
        }
        if p.skipped {
            problems.extend(p.problems);
            continue;
        }
        total_lines += p.lines;
        total_bytes += p.bytes;
        problems.extend(p.problems);
        conns.extend(p.conns);
        per_file.push(p.matches);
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
