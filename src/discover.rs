//! 目录批量扫描：递归找出所有日志文件，**扫不动的直接跳过并记录原因**。
//!
//! 入口 [`scan_dirs`]，返回 [`ScanOutcome`]（命中文件、跳过项、计数）。
//! 判定完全靠 [`crate::logparse::sniff_file`] 的内容嗅探，不依赖扩展名。
//!
//! 跳过策略：目录不存在/无权限、子目录读取失败、文件读失败、数量超限
//! （默认 500 个日志 / 5 万条目）都会记进 `skipped` 而不中断；内容不像日志的只计数。

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use crate::logparse;

/// 扫描参数
#[derive(Debug, Clone)]
pub struct ScanOptions {
    /// 递归层数（1 = 只看目录本身）
    pub depth: usize,
    /// 最多收集多少个日志文件
    pub max_files: usize,
    /// 最多访问多少个条目（防止在巨型目录里卡死）
    pub max_entries: usize,
}

impl Default for ScanOptions {
    fn default() -> Self {
        Self {
            depth: 2,
            max_files: 500,
            max_entries: 50_000,
        }
    }
}

/// 一个需要提示给用户的跳过项（不可读目录 / 读失败的文件 / 超限）
#[derive(Debug, Clone)]
pub struct Skipped {
    pub path: PathBuf,
    pub reason: String,
}

/// 扫描结果
#[derive(Debug, Default, Clone)]
pub struct ScanOutcome {
    /// 命中的日志文件（已去重、已排序）
    pub files: Vec<PathBuf>,
    /// 需要提示的异常跳过项
    pub skipped: Vec<Skipped>,
    /// 扫描过的目录数
    pub dirs: usize,
    /// 检查过的文件数
    pub visited: usize,
    /// 内容不像日志而跳过的文件数
    pub not_log: usize,
}

/// 目录名黑名单：这些东西里不可能有游戏日志，进去只会浪费时间
const SKIP_DIRS: [&str; 8] = [
    ".git",
    ".github",
    "target",
    "vendor",
    "node_modules",
    "AppData",
    "Windows",
    "Program Files",
];

fn should_skip_dir(name: &str) -> bool {
    SKIP_DIRS.contains(&name) || name.starts_with('.')
}

/// 批量扫描多个目录并合并结果。
///
/// 任何"扫不动"的情况（目录不存在、无权限、读取失败、超限）都不会中断，
/// 只会记进 [`ScanOutcome::skipped`]，由调用方展示。
pub fn scan_dirs(dirs: &[PathBuf], opts: &ScanOptions) -> ScanOutcome {
    let mut out = ScanOutcome::default();
    let mut seen: BTreeSet<PathBuf> = BTreeSet::new();

    for dir in dirs {
        out.dirs += 1;

        let meta = match std::fs::metadata(dir) {
            Ok(m) => m,
            Err(e) => {
                out.skipped.push(Skipped {
                    path: dir.clone(),
                    reason: format!("无法访问：{e}"),
                });
                continue;
            }
        };
        if !meta.is_dir() {
            out.skipped.push(Skipped {
                path: dir.clone(),
                reason: "不是目录".to_string(),
            });
            continue;
        }

        walk(dir, opts.depth, opts, &mut out, &mut seen);
    }

    out.files.sort();
    out
}

fn walk(
    dir: &Path,
    depth: usize,
    opts: &ScanOptions,
    out: &mut ScanOutcome,
    seen: &mut BTreeSet<PathBuf>,
) {
    let rd = match std::fs::read_dir(dir) {
        Ok(r) => r,
        Err(e) => {
            out.skipped.push(Skipped {
                path: dir.to_path_buf(),
                reason: format!("无法读取目录：{e}"),
            });
            return;
        }
    };

    for entry in rd {
        if out.visited >= opts.max_entries {
            if !out.skipped.iter().any(|s| s.reason.starts_with("超过")) {
                out.skipped.push(Skipped {
                    path: dir.to_path_buf(),
                    reason: format!("访问条目超过 {} 上限，已停止继续扫描", opts.max_entries),
                });
            }
            return;
        }
        // 日志数量到上限：记一次原因再停，避免把整棵目录树扫完
        if out.files.len() >= opts.max_files {
            if !out.skipped.iter().any(|s| s.reason.starts_with("超过")) {
                out.skipped.push(Skipped {
                    path: dir.to_path_buf(),
                    reason: format!("达到 {} 个日志上限，后续文件已忽略", opts.max_files),
                });
            }
            return;
        }

        let entry = match entry {
            Ok(e) => e,
            Err(e) => {
                out.skipped.push(Skipped {
                    path: dir.to_path_buf(),
                    reason: format!("目录项读取失败：{e}"),
                });
                continue;
            }
        };
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();

        let ft = match entry.file_type() {
            Ok(t) => t,
            Err(e) => {
                out.skipped.push(Skipped {
                    path,
                    reason: format!("无法判断类型：{e}"),
                });
                continue;
            }
        };

        if ft.is_dir() {
            // depth = 1 表示只看本层，所以还有余量才继续下钻
            if depth > 1 && !should_skip_dir(&name) {
                walk(&path, depth - 1, opts, out, seen);
            }
            continue;
        }

        // 符号链接/普通文件都当文件处理；先做一次嗅探
        out.visited += 1;
        let sn = logparse::sniff_file(&path);
        if !sn.is_log {
            // 非日志文件不逐个记录，只计数，避免刷屏
            out.not_log += 1;
            continue;
        }

        if out.files.len() >= opts.max_files {
            continue;
        }

        // 用 canonicalize 去重；失败则退回原路径
        let key = std::fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
        if seen.insert(key) {
            out.files.push(path);
        }
    }
}
