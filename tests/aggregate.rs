//! 群体统计测试：合并去重、S 组对比、冻结检测、定位与迷你图。

use paj_match_report::aggregate;
use paj_match_report::logparse;
use paj_match_report::report;

/// 造一局：我方 me(elo 可调) + b2，敌方 a1(1300) + a2(900) + 1 个人机
fn make_match(
    map_guid: &str,
    date: &str,
    me_elo: f64,
    win: Option<bool>,
) -> paj_match_report::model::Match {
    let line = format!(
        "[10:00:05.000] M [SCRIPT] INFO-[x][CombatGameStart]Recieve CombatGameStart, player:me, combat_info:{{'cid': 'cc1', 'mid': '1.1.1.1', 'server_name': 'cc1_combat_1', 'subid': 1, 'gate_ip': '1.1.1.1', 'gate_port': 1000, 'faction_players': [['a1', 'a2', 'bot1'], ['me', 'b2']], 'players_info': {{'a1': {{'name': '敌人甲', 'is_robot': False, 'rank_level': 20, 'rank_score': 1200, 'match_score': 1000, 'model_rank_elo': 1300, 'amended_score': 1200, 'group_guid': 'g9', 'fuli_exp_parm': {{'5v0': {{'is_supai': False}}}}}}, 'a2': {{'name': '敌人乙', 'is_robot': False, 'rank_level': 18, 'rank_score': 900, 'match_score': 800, 'model_rank_elo': 900, 'amended_score': 900, 'group_guid': 'g9', 'fuli_exp_parm': {{'5v0': {{'is_supai': True}}}}}}, 'bot1': {{'name': '人机丙', 'is_robot': True, 'group_guid': ''}}, 'me': {{'name': '我', 'is_robot': False, 'rank_level': 21, 'rank_score': 965, 'match_score': 956, 'model_rank_elo': {me_elo}, 'amended_score': 965, 'group_guid': 'gm', 'fuli_exp_parm': {{'5v0': {{'is_supai': True}}}}}}, 'b2': {{'name': '队友丁', 'is_robot': False, 'rank_level': 19, 'rank_score': 1100, 'match_score': 1000, 'model_rank_elo': 1200, 'amended_score': 1100, 'group_guid': 'gb'}}}}, 'map_guid': '{map_guid}', 'map_name': 'pvp_5v5_match_pre', 'match_id': 3}}"
    );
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
