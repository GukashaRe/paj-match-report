//! 群体统计测试：合并去重、S 组对比、冻结检测、定位与迷你图。

use paj_match_report::aggregate;
use paj_match_report::logparse;
use paj_match_report::model::Conn;
use paj_match_report::report;

/// 一局的 CombatGameStart 日志行（模板）
fn match_line(map_guid: &str, me_elo: f64) -> String {
    format!(
        "[10:00:05.000] M [SCRIPT] INFO-[x][CombatGameStart]Recieve CombatGameStart, player:me, combat_info:{{'cid': 'cc1', 'mid': '1.1.1.1', 'server_name': 'cc1_combat_1', 'subid': 1, 'gate_ip': '1.1.1.1', 'gate_port': 1000, 'faction_players': [['a1', 'a2', 'bot1'], ['me', 'b2']], 'players_info': {{'a1': {{'name': '敌人甲', 'is_robot': False, 'rank_level': 20, 'rank_score': 1200, 'match_score': 1000, 'model_rank_elo': 1300, 'amended_score': 1200, 'group_guid': 'g9', 'fuli_exp_parm': {{'5v0': {{'is_supai': False}}}}}}, 'a2': {{'name': '敌人乙', 'is_robot': False, 'rank_level': 18, 'rank_score': 900, 'match_score': 800, 'model_rank_elo': 900, 'amended_score': 900, 'group_guid': 'g9', 'fuli_exp_parm': {{'5v0': {{'is_supai': True}}}}}}, 'bot1': {{'name': '人机丙', 'is_robot': True, 'group_guid': ''}}, 'me': {{'name': '我', 'is_robot': False, 'rank_level': 21, 'rank_score': 965, 'match_score': 956, 'model_rank_elo': {me_elo}, 'amended_score': 965, 'group_guid': 'gm', 'fuli_exp_parm': {{'5v0': {{'is_supai': True}}}}}}, 'b2': {{'name': '队友丁', 'is_robot': False, 'rank_level': 19, 'rank_score': 1100, 'match_score': 1000, 'model_rank_elo': 1200, 'amended_score': 1100, 'group_guid': 'gb'}}}}, 'map_guid': '{map_guid}', 'map_name': 'pvp_5v5_match_pre', 'match_id': 3}}"
    )
}

/// 造一局：我方 me(elo 可调) + b2，敌方 a1(1300) + a2(900) + 1 个人机
fn make_match(
    map_guid: &str,
    date: &str,
    me_elo: f64,
    win: Option<bool>,
) -> paj_match_report::model::Match {
    let line = match_line(map_guid, me_elo);
    let text = format!("2026-12-04 10:00:00 fake header\n{line}\n");
    let mut scan = logparse::scan_text(&text, "t.txt");
    assert_eq!(scan.matches.len(), 1, "模板应能解析出 1 局");
    let mut m = scan.matches.pop().unwrap();
    m.win = win;
    m.date = date.to_string();
    m
}

#[test]
fn merge_dedups_by_map_guid() {
    let a = make_match("map-1", "2026-12-04", 1156.0, Some(true));
    let b = make_match("map-1", "2026-12-04", 1156.0, Some(true));
    let merged = aggregate::merge_matches(vec![vec![a], vec![b]]);
    assert_eq!(merged.len(), 1, "同一 map_guid 只保留一局");
}

#[test]
fn merge_sorts_by_date_and_renumbers() {
    let m1 = make_match("m1", "2026-12-06", 1156.0, Some(true));
    let m2 = make_match("m2", "2026-12-04", 1156.0, Some(false));
    let merged = aggregate::merge_matches(vec![vec![m1], vec![m2]]);
    assert_eq!(merged.len(), 2);
    assert_eq!(merged[0].date, "2026-12-04", "早的在前");
    assert_eq!(merged[0].seq, 1);
    assert_eq!(merged[1].seq, 2);
}

#[test]
fn s_vs_non_s_counts_player_games() {
    let m1 = make_match("m1", "2026-12-04", 1156.0, Some(true));
    let m2 = make_match("m2", "2026-12-04", 1156.0, Some(false));
    let c = aggregate::s_vs_non_s(&[m1, m2]);
    // 每局 4 个真人：S = me + a2，非 S = a1 + b2
    assert_eq!(c.s.n, 4);
    assert_eq!(c.non_s.n, 4);
    assert_eq!(c.s.wins, 2, "赢的那局 S 组 2 人各记 1 胜");
    assert_eq!(c.non_s.wins, 2);
    assert_eq!(c.games, 2);
    assert!((c.s.rate() - 0.5).abs() < 1e-9);
    assert!((c.p - 1.0).abs() < 1e-6, "五五开时 p 应接近 1");
}

#[test]
fn s_vs_non_s_skips_ai_games() {
    let mut m = make_match("m1", "2026-12-04", 1156.0, Some(true));
    // 把敌人都变成人机 → 该局是「人机局」，应被跳过
    for p in m.enemies.iter_mut() {
        p.is_robot = true;
    }
    let c = aggregate::s_vs_non_s(&[m]);
    assert_eq!(c.games, 0);
    assert_eq!(c.s.n, 0);
}

#[test]
fn freeze_detects_unchanged_elo_run() {
    let ms = vec![
        make_match("m1", "2026-12-04", 1156.0, Some(true)),
        make_match("m2", "2026-12-05", 1156.0, Some(false)),
        make_match("m3", "2026-12-06", 1156.0, Some(true)),
        make_match("m4", "2026-12-07", 1200.0, Some(true)),
    ];
    let spans = aggregate::detect_freezes(&ms, "me", 2);
    assert_eq!(spans.len(), 1);
    assert_eq!(spans[0].len, 3);
    assert_eq!(spans[0].elo, 1156.0);
    assert_eq!(spans[0].wins, 2);
}

#[test]
fn no_freeze_when_elo_changes_every_game() {
    let ms = vec![
        make_match("m1", "2026-12-04", 1100.0, Some(true)),
        make_match("m2", "2026-12-05", 1110.0, Some(true)),
        make_match("m3", "2026-12-06", 1120.0, Some(true)),
    ];
    assert!(aggregate::detect_freezes(&ms, "me", 2).is_empty());
}

#[test]
fn position_compares_me_against_team_enemy_and_table() {
    let m = make_match("m1", "2026-12-04", 1156.0, Some(true));
    let pos = aggregate::position(&m, "me", |p| p.model_rank_elo);
    assert_eq!(pos.mine, Some(1156.0));
    assert_eq!(pos.team, Some(1178.0), "(1156+1200)/2");
    assert_eq!(pos.enemy, Some(1100.0), "(1300+900)/2，人机排除");
    assert_eq!(pos.table, Some(1139.0), "(1156+1200+1300+900)/4");
    assert_eq!(pos.enemy_min, Some(900.0));
}

#[test]
fn sparkline_maps_values_to_blocks() {
    let s = aggregate::sparkline(&[0.0, 0.5, 1.0]);
    assert_eq!(s.chars().count(), 3);
    assert!(s.chars().all(|c| ('▁'..='█').contains(&c)));
    // 单调不降
    let v: Vec<char> = s.chars().collect();
    assert!(v[0] <= v[1] && v[1] <= v[2]);
    assert_eq!(aggregate::sparkline(&[]), "");
}

#[test]
fn trends_bucket_by_day_when_multiple_days() {
    let ms = vec![
        make_match("m1", "2026-12-04", 1156.0, Some(true)),
        make_match("m2", "2026-12-04", 1156.0, Some(false)),
        make_match("m3", "2026-12-05", 1200.0, Some(true)),
    ];
    let t = aggregate::trends(&ms, "me");
    assert_eq!(t.len(), 2);
    assert_eq!(t[0].games, 2);
    assert_eq!(t[1].games, 1);
    assert_eq!(t[1].elo, Some(1200.0));
}

#[test]
fn report_renders_group_and_freeze_tables() {
    let m1 = make_match("m1", "2026-12-04", 1156.0, Some(true));
    let m2 = make_match("m2", "2026-12-05", 1156.0, Some(false));
    let ms = vec![m1, m2];
    let c = aggregate::s_vs_non_s(&ms);
    let s = report::render_s_comp(&c, false);
    assert!(s.contains("S 组"));
    assert!(s.contains("胜率"));

    let spans = aggregate::detect_freezes(&ms, "me", 2);
    let f = report::render_freezes(&spans, false);
    assert!(f.contains("1156"));
    assert!(f.contains("连续"));
}

// ───────────────────────────── 0.6.0：每日汇总 / 玩家相遇 / 连接归属 ─────────────────────────────

#[test]
fn daily_stats_groups_by_date() {
    let ms = vec![
        make_match("d1", "2026-12-04", 1156.0, Some(true)),
        make_match("d2", "2026-12-04", 1200.0, Some(false)),
        make_match("d3", "2026-12-05", 1210.0, Some(true)),
    ];
    let days = aggregate::daily_stats(&ms, "me");
    assert_eq!(days.len(), 2);
    assert_eq!(days[0].date, "2026-12-04");
    assert_eq!(days[0].games, 2);
    assert_eq!(days[0].wins, 1);
    assert_eq!(days[0].losses, 1);
    assert_eq!(days[0].first_elo, Some(1156.0));
    assert_eq!(days[0].last_elo, Some(1200.0));
    assert_eq!(days[1].date, "2026-12-05");
    assert_eq!(days[1].games, 1);
}

#[test]
fn encounters_counts_ally_and_enemy_roles() {
    let ms = vec![
        make_match("e1", "2026-12-04", 1156.0, Some(true)),
        make_match("e2", "2026-12-05", 1156.0, Some(false)),
    ];
    let list = aggregate::encounters(&ms, "me", 10);
    assert_eq!(list.len(), 3, "除我以外的 3 名真人");

    let mate = list.iter().find(|e| e.name == "队友丁").unwrap();
    assert_eq!(mate.games, 2);
    assert_eq!(mate.as_ally, 2);
    assert_eq!(mate.as_enemy, 0);
    assert_eq!(mate.wins, 1, "1 胜 1 负");
    assert_eq!(mate.last_seen, "2026-12-05");

    let foe = list.iter().find(|e| e.name == "敌人甲").unwrap();
    assert_eq!(foe.games, 2);
    assert_eq!(foe.as_ally, 0);
    assert_eq!(foe.as_enemy, 2);
    // 人机不在统计里
    assert!(list.iter().all(|e| e.name != "人机丙"));
}

#[test]
fn encounters_respects_limit() {
    let ms = vec![
        make_match("l1", "2026-12-04", 1156.0, Some(true)),
        make_match("l2", "2026-12-05", 1156.0, Some(true)),
    ];
    let list = aggregate::encounters(&ms, "me", 2);
    assert_eq!(list.len(), 2);
}

#[test]
fn connection_attribution_respects_date() {
    let m1 = make_match("c1", "2026-12-04", 1156.0, Some(true));
    let m2 = make_match("c2", "2026-12-05", 1156.0, Some(true));

    let conns = vec![
        Conn {
            time: "10:05:00.000".to_string(),
            secs: 10.0 * 3600.0 + 5.0 * 60.0,
            date: "2026-12-04".to_string(),
            from: "客户端".to_string(),
            to: "1.1.1.1:1".to_string(),
        },
        Conn {
            time: "10:05:00.000".to_string(),
            secs: 10.0 * 3600.0 + 5.0 * 60.0,
            date: "2026-12-05".to_string(),
            from: "客户端".to_string(),
            to: "2.2.2.2:2".to_string(),
        },
    ];

    // 走真实的 merge 流程（排序 + 重新编号），否则两个 match 的 seq 都是 1
    let matches = aggregate::merge_matches(vec![vec![m1], vec![m2]]);
    let out = report::render_connections(&conns, &matches, false);
    let line_day1 = out.lines().find(|l| l.contains("1.1.1.1:1")).unwrap();
    let line_day2 = out.lines().find(|l| l.contains("2.2.2.2:2")).unwrap();
    assert!(
        line_day1.contains("第 1 局"),
        "12-04 的连接应归第 1 局: {line_day1}"
    );
    assert!(
        line_day2.contains("第 2 局"),
        "12-05 的连接应归第 2 局: {line_day2}"
    );
}

#[test]
fn match_wait_typing_and_surrender() {
    let guid = "6b12b04aed3847ed403c9321";
    let mut text = String::from("2026-12-04 10:00:00 fake header\n");
    // 09:59:40 开始匹配，10:00:00 匹配成功 → 等待 20s
    text.push_str(
        "[09:59:40.000] M [SCRIPT] INFO-[x][PlayerEvent][EventOnPlayerStartMatchStart]\n",
    );
    text.push_str(&format!(
        "[10:00:00.000] M [SCRIPT] INFO-[mb\\components\\player_match_logic.py:795][MatchSuccess][Match] MatchSuccess, map_guid:{guid}, start_tick:1\n"
    ));
    text.push_str(&match_line(guid, 1156.0));
    text.push('\n');
    // 匹配期间取消过 1 次（在成功之前）
    text.push_str("[09:59:50.000] M [SCRIPT] INFO-[mb\\components\\player_match_logic.py:356][CancelMatch][CancelMatch] send request succ, reason: 1\n");
    text.push_str("[10:01:00.000] M [SCRIPT] INFO-[engine\\cocos_ext\\uiext_base.py:2837][_OnInputEvent][RichTextFieldKeyboard] script_callback name=OnInputConfirmed input_length=12\n");
    text.push_str("[10:01:01.000] M [SCRIPT] INFO-[engine\\cocos_ext\\uiext_base.py:2837][_OnInputEvent][RichTextFieldKeyboard] script_callback name=OnInputConfirmed input_length=0\n");
    text.push_str("[10:01:02.000] M [SCRIPT] INFO-[gcore\\notifys\\surrender_notify.py:10][RunNotify][Surrender][Client] NotifySomeoneSurrender player_guid=931 is_surrender=True total=3\n");

    let scan = logparse::scan_text(&text, "t.txt");
    assert_eq!(scan.matches.len(), 1);
    let m = &scan.matches[0];
    assert_eq!(m.match_wait_secs, Some(20.0), "匹配成功 - 最近一次开始匹配");
    assert_eq!(m.match_cancels, 1, "成功前取消过 1 次");
    assert_eq!(m.type_msgs, 1, "input_length=0 不计");
    assert_eq!(m.type_chars, 12);
    assert_eq!(m.surrender_max_votes, Some(3));
}

#[test]
fn parallel_scan_matches_sequential() {
    // 拼一个 > 512KB 的日志（足够触发分块并行），验证两条路径结果逐字节一致
    let mut text = String::from("2026-12-04 10:00:00 fake header\n");
    for i in 0..360u32 {
        let guid = format!("{:024x}", i + 1);
        let sec = i * 2;
        let t = format!("10:{:02}:{:02}.000", sec / 60, sec % 60);
        let t2 = format!("10:{:02}:{:02}.000", (sec + 1) / 60, (sec + 1) % 60);
        text.push_str(&format!(
            "[{t}] M [SCRIPT] INFO-[x][PlayerEvent][EventOnPlayerStartMatchStart]\n"
        ));
        text.push_str(&format!(
            "[{t}] M [SCRIPT] INFO-[mb\\components\\player_match_logic.py:795][MatchSuccess][Match] MatchSuccess, map_guid:{guid}, start_tick:1\n"
        ));
        text.push_str(&match_line(&guid, 1156.0).replacen("[10:00:05.000]", &format!("[{t}]"), 1));
        text.push('\n');
        text.push_str(&format!(
            "[{t2}] M [SCRIPT] INFO-[x][OnInputConfirmed] script_callback name=OnInputConfirmed input_length=7\n"
        ));
    }
    assert!(
        text.len() > 512 * 1024,
        "测试文本只有 {} 字节，不足以触发并行",
        text.len()
    );

    let seq = logparse::scan_text(&text, "t.txt");
    let par = logparse::scan_text_parallel(&text, "t.txt");

    assert_eq!(seq.matches.len(), 360);
    assert_eq!(seq.matches.len(), par.matches.len());
    assert_eq!(seq.conns.len(), par.conns.len());
    assert_eq!(seq.problems, par.problems);
    assert_eq!(format!("{:?}", seq.matches), format!("{:?}", par.matches));

    // 跨块边界也不能丢事件：每局的打字发言、匹配等待都应一致
    assert!(par
        .matches
        .iter()
        .all(|m| m.type_msgs == 1 && m.type_chars == 7));
    assert!(par.matches.iter().all(|m| m.match_wait_secs == Some(0.0)));
}
