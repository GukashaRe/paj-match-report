//! 内容嗅探测试：不依赖扩展名识别日志文件。

use std::fs;
use std::path::PathBuf;

use paj_match_report::logparse;

/// 测试用临时目录：放在 target/ 下，避免系统 TEMP 在受限环境里不可写
fn tmp_dir(tag: &str) -> PathBuf {
    let base = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join("test-tmp");
    let d = base.join(format!("sniff-{}-{}", tag, std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn detects_real_log_markers() {
    assert!(logparse::looks_like_game_log(
        "[20:02:41.961] M [CLIENT] Change Work Dir /storage/emulated/0/.../Netease/moba"
    ));
    assert!(logparse::looks_like_game_log(
        "[20:21:38.611] M ... Recieve CombatGameStart, player:g1"
    ));
    assert!(logparse::looks_like_game_log(
        "[20:04:52.005] [SCRIPT] [asiocore][INFO][...] start"
    ));
    // 两个弱特征拼起来也算
    assert!(logparse::looks_like_game_log(
        "[SCRIPT] xxx\n[DEVICE] eglCreateWindowSurface OK"
    ));
}

#[test]
fn rejects_non_logs() {
    assert!(!logparse::looks_like_game_log(""));
    assert!(!logparse::looks_like_game_log("hello world\n"));
    assert!(!logparse::looks_like_game_log("{\"json\": true}"));
    assert!(!logparse::looks_like_game_log(
        "just a report\n│ 局 │ 开始 │\n│ 1 │ 20:21:38 │"
    ));
    // 只有一个弱特征不够
    assert!(!logparse::looks_like_game_log("some [SCRIPT] noise only"));
}

#[test]
fn sniff_text_reports_combat() {
    let s = logparse::sniff_text("[10:00:00.000] CombatGameStart ... ");
    assert!(s.is_log && s.has_combat);

    let s = logparse::sniff_text("[DEVICE] egl init\n[SCRIPT] boot");
    assert!(s.is_log && !s.has_combat);
}

#[test]
fn sniff_file_ignores_extension() {
    let dir = tmp_dir("ext");

    // 1) 无扩展名的日志
    let no_ext = dir.join("game_log_no_suffix");
    fs::write(
        &no_ext,
        "[10:00:00.000] [SCRIPT] INFO CombatGameStart, player:g1\n",
    )
    .unwrap();
    assert!(logparse::sniff_file(&no_ext).is_log);

    // 2) 奇怪扩展名但内容是日志
    let weird = dir.join("dump.dat");
    fs::write(
        &weird,
        "[10:00:00.000] M [CLIENT] Change Work Dir /x/Netease/moba\n",
    )
    .unwrap();
    assert!(logparse::sniff_file(&weird).is_log);

    // 3) .txt 但不是日志
    let fake = dir.join("notes.txt");
    fs::write(&fake, "今天吃了拉面\n明天再说\n").unwrap();
    assert!(!logparse::sniff_file(&fake).is_log);

    // 4) 二进制内容
    let bin = dir.join("blob.bin");
    fs::write(&bin, [0u8, 1, 2, 3, 0, 255, 254]).unwrap();
    assert!(!logparse::sniff_file(&bin).is_log);

    // 5) 空文件
    let empty = dir.join("empty");
    fs::write(&empty, "").unwrap();
    assert!(!logparse::sniff_file(&empty).is_log);

    fs::remove_dir_all(&dir).ok();
}

#[test]
fn sniff_file_missing_path_is_safe() {
    let missing = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join("definitely-missing-file-xyz");
    assert!(!logparse::sniff_file(&missing).is_log);
}
