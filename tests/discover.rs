//! 目录批量扫描测试：命中、跳过、深度、去重、异常容错。

use std::fs;
use std::path::PathBuf;

use paj_match_report::discover::{scan_dirs, ScanOptions};

const LOG_A: &str = "[10:00:00.000] M [CLIENT] Change Work Dir /x/Netease/moba\n\
[10:00:05.000] M [SCRIPT] INFO CombatGameStart, player:g1\n";
const LOG_B: &str = "[11:00:00.000] M [DEVICE] egl init\n[SCRIPT] boot\nCombatGameStart\n";

/// 测试用临时目录：放在 target/ 下，避免系统 TEMP 在受限环境里不可写
fn tmp_root(tag: &str) -> PathBuf {
    let base = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join("test-tmp");
    let d = base.join(format!("discover-{}-{}", tag, std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn scans_nested_dirs_and_skips_non_logs() {
    let root = tmp_root("nested");
    fs::write(root.join("a.dat"), LOG_A).unwrap();
    fs::write(root.join("notes.txt"), "今天吃了拉面\n").unwrap();
    fs::create_dir_all(root.join("sub")).unwrap();
    fs::write(root.join("sub").join("b_nosuffix"), LOG_B).unwrap();
    fs::create_dir_all(root.join("sub").join("deep")).unwrap();
    fs::write(root.join("sub").join("deep").join("c.log"), LOG_A).unwrap();

    let out = scan_dirs(
        std::slice::from_ref(&root),
        &ScanOptions {
            depth: 3,
            ..Default::default()
        },
    );
    assert_eq!(out.dirs, 1);
    assert_eq!(
        out.files.len(),
        3,
        "a.dat + sub/b_nosuffix + sub/deep/c.log"
    );
    assert_eq!(out.not_log, 1, "notes.txt 被跳过");
    assert!(out
        .files
        .iter()
        .all(|p| p.file_name().unwrap().to_string_lossy().ne("notes.txt")));

    fs::remove_dir_all(&root).ok();
}

#[test]
fn depth_limits_recursion() {
    let root = tmp_root("depth");
    fs::create_dir_all(root.join("l1").join("l2")).unwrap();
    fs::write(root.join("top.log"), LOG_A).unwrap();
    fs::write(root.join("l1").join("mid.log"), LOG_A).unwrap();
    fs::write(root.join("l1").join("l2").join("deep.log"), LOG_A).unwrap();

    let shallow = scan_dirs(
        std::slice::from_ref(&root),
        &ScanOptions {
            depth: 1,
            ..Default::default()
        },
    );
    assert_eq!(shallow.files.len(), 1, "depth=1 只看本层");

    let deeper = scan_dirs(
        std::slice::from_ref(&root),
        &ScanOptions {
            depth: 3,
            ..Default::default()
        },
    );
    assert_eq!(deeper.files.len(), 3);
    fs::remove_dir_all(&root).ok();
}

#[test]
fn missing_dir_is_skipped_not_fatal() {
    let missing = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join("discover-missing-xyz");
    let out = scan_dirs(std::slice::from_ref(&missing), &ScanOptions::default());
    assert!(out.files.is_empty());
    assert_eq!(out.skipped.len(), 1);
    assert!(out.skipped[0].reason.contains("无法访问"));
}

#[test]
fn same_dir_twice_is_deduped() {
    let root = tmp_root("dedupe");
    fs::write(root.join("only.log"), LOG_A).unwrap();
    let out = scan_dirs(&[root.clone(), root.clone()], &ScanOptions::default());
    assert_eq!(out.files.len(), 1, "同一文件只算一次");
    assert_eq!(out.dirs, 2);
    fs::remove_dir_all(&root).ok();
}

#[test]
fn noise_dirs_are_not_entered() {
    let root = tmp_root("noise");
    fs::create_dir_all(root.join("target")).unwrap();
    fs::write(root.join("target").join("hidden.log"), LOG_A).unwrap();
    fs::write(root.join("real.log"), LOG_A).unwrap();

    let out = scan_dirs(
        std::slice::from_ref(&root),
        &ScanOptions {
            depth: 3,
            ..Default::default()
        },
    );
    assert_eq!(out.files.len(), 1, "target/ 被跳过");
    fs::remove_dir_all(&root).ok();
}

#[test]
fn max_files_caps_collection() {
    let root = tmp_root("cap");
    for i in 0..8 {
        fs::write(root.join(format!("g{i}.log")), LOG_A).unwrap();
    }
    let out = scan_dirs(
        std::slice::from_ref(&root),
        &ScanOptions {
            depth: 1,
            max_files: 3,
            ..Default::default()
        },
    );
    assert_eq!(out.files.len(), 3);
    assert!(!out.skipped.is_empty(), "超限应记录跳过原因");
    fs::remove_dir_all(&root).ok();
}

#[test]
fn empty_dir_yields_nothing_without_error() {
    let root = tmp_root("empty");
    let out = scan_dirs(std::slice::from_ref(&root), &ScanOptions::default());
    assert!(out.files.is_empty());
    assert!(out.skipped.is_empty());
    assert_eq!(out.not_log, 0);
    fs::remove_dir_all(&root).ok();
}
