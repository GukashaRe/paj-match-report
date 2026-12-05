//! 集成测试：解析、车队识别、`--me` 选择、统计口径。

use paj_match_report::{logparse, model::Player, pyval::parse_literal, selection, util};

/// 造一条最小的 CombatGameStart 日志行（字段与真实日志同构）
fn combat_line(time: &str, my_guid: &str, me_elo: f64) -> String {
    format!(
        "[{time}] M [SCRIPT] INFO-[mb\\components\\player_combat_logic.py:271][CombatGameStart]Recieve CombatGameStart, player:{my_guid}, combat_info:{{'cid': 'cc9999', 'mid': '10.0.0.1', 'server_name': 'cc9999_combat_1', 'subid': 999, 'gate_ip': '10.0.0.1', 'gate_port': 20001, 'audience': [], 'faction_players': [['a1', 'a2', 'bot1'], ['{my_guid}', 'b2']], 'players_info': {{'a1': {{'name': '敌人甲', 'is_robot': False, 'rank_level': 20, 'rank_score': 1200, 'match_score': 1000, 'model_rank_elo': 1300, 'amended_score': 1200, 'group_guid': 'g9', 'fuli_exp_parm': {{'5v0': {{'is_supai': False, 'fixed_ai_faction': 1}}, 'fuwen_fuli': {{'xingming_ai_3lose_prob': 0.0}}, 'fuli_proto_exp': {{'group': 1}}}}}}, 'a2': {{'name': '敌人乙', 'is_robot': False, 'rank_level': 18, 'rank_score': 900, 'match_score': 800, 'model_rank_elo': 900, 'amended_score': 900, 'group_guid': 'g9', 'fuli_exp_parm': {{'5v0': {{'is_supai': True}}, 'fuwen_fuli': {{'xingming_ai_3lose_prob': 0.45}}, 'fuli_proto_exp': {{'group': 2}}}}}}, 'bot1': {{'name': '人机丙', 'is_robot': True, 'rank_level': 15, 'rank_score': 0, 'match_score': 0, 'model_rank_elo': 0, 'amended_score': 0, 'group_guid': ''}}, '{my_guid}': {{'name': '我', 'is_robot': False, 'rank_level': 21, 'rank_score': 965, 'match_score': 956, 'model_rank_elo': {me_elo:.1}, 'amended_score': 965, 'group_guid': 'gm', 'fuli_exp_parm': {{'5v0': {{'is_supai': True, 'fixed_ai_faction': 1}}, 'fuwen_fuli': {{'xingming_ai_3lose_prob': 0.0}}, 'fuli_proto_exp': {{'group': 3}}}}}}, 'b2': {{'name': '队友丁', 'is_robot': False, 'rank_level': 19, 'rank_score': 1100, 'match_score': 1000, 'model_rank_elo': 1200, 'amended_score': 1100, 'group_guid': 'gb'}}}}, 'map_guid': 'map1', 'map_name': 'pvp_5v5_match_pre', 'match_id': 3, 'nat_map': {{'0_10_1': '1.1.1.1:1000', '0_10_2': '2.2.2.2:1000'}}}}"
    )
}

fn sample_log() -> String {
    let mut s = String::new();
    s.push_str("[10:00:00.000] M init\n");
    s.push_str(&combat_line("10:00:05.000", "me", 1100.0));
    s.push_str("\n[10:05:00.000] M [SCRIPT] INFO-[x][GameOverTask] start do func: GameOverTask_ClearWork\n");
    s.push_str("[10:05:02.000] M [SCRIPT] INFO-[sound_mgr.py:460][SetBackgroundMusicState][SoundMgr] Now music state is [scoreboard_victory]\n");
    s.push_str(
        "[10:00:06.000] M [SCRIPT] INFO-[KcpClient.py:20] - async_connect to 10.0.0.1:20001\n",
    );
    s.push_str("[10:00:07.000] M [SCRIPT] INFO-[x] stuck_data: {'stuck_time': 5000, 'avg_rtt': 60, 'max_rtt': 90}\n");
    s
}

#[test]
fn parse_literal_handles_python_dict() {
    let v = parse_literal("{'a': 1, 'b': [True, None, '中文'], 'c': {'d': -2.5}}").unwrap();
    assert_eq!(v.get("a").and_then(|x| x.as_num()), Some(1.0));
    let b = v.get("b").and_then(|x| x.as_list()).unwrap();
    assert_eq!(b.len(), 3);
    assert_eq!(b[1], paj_match_report::pyval::Val::Null);
    assert_eq!(b[2].as_str(), Some("中文"));
    assert_eq!(
        v.get("c").and_then(|x| x.get("d")).and_then(|x| x.as_num()),
        Some(-2.5)
    );
}

#[test]
fn scan_finds_one_match_with_correct_factions() {
    let scan = logparse::scan_log(&sample_log());
    assert_eq!(scan.matches.len(), 1, "应解析出 1 局");
    let m = &scan.matches[0];
    assert_eq!(m.cid, "cc9999");
    assert_eq!(m.subid, "999");
    assert_eq!(m.map_name, "pvp_5v5_match_pre");
    assert_eq!(m.ally_faction, 2, "我 在第二个阵营");
    assert_eq!(m.allies.len(), 2);
    assert_eq!(m.enemies.len(), 3);
    assert_eq!(m.win, Some(true));
    assert_eq!(m.duration_secs, Some(295.0));
    assert_eq!(m.net.count, 1, "stuck_data 应归到本局");
    assert_eq!(m.hero_id, None);
}

#[test]
fn ai_and_zero_scores_are_excluded_from_means() {
    let scan = logparse::scan_log(&sample_log());
    let m = &scan.matches[0];
    let enemy_elo = util::mean(&util::collect(&m.enemies, |p| p.model_rank_elo)).unwrap();
    assert_eq!(enemy_elo, 1100.0, "人机不参与均值：(1300+900)/2");
    let ally_elo = util::mean(&util::collect(&m.allies, |p| p.model_rank_elo)).unwrap();
    assert_eq!(ally_elo, 1150.0, "(1100+1200)/2");
}

#[test]
fn squads_detected_by_group_guid() {
    let scan = logparse::scan_log(&sample_log());
    let squads = paj_match_report::report::squad_letters(&scan.matches[0]);
    assert_eq!(squads.len(), 1, "只有 a1+a2 构成车队");
    assert_eq!(squads[0].1, 'A');
}

#[test]
fn default_me_is_log_owner() {
    let mut scan = logparse::scan_log(&sample_log());
    let hit = selection::apply_me(&mut scan.matches, "me");
    assert_eq!(hit, 1);
    let m = &scan.matches[0];
    assert!(m.allies.iter().any(|p| p.is_me && p.name == "我"));
    assert_eq!(m.allies.iter().filter(|p| p.is_me).count(), 1);
}

#[test]
fn can_switch_me_to_another_player() {
    let mut scan = logparse::scan_log(&sample_log());
    let guid = selection::resolve_me(&scan.matches, "敌人甲").unwrap();
    assert_eq!(guid, "a1");
    let hit = selection::apply_me(&mut scan.matches, &guid);
    assert_eq!(hit, 1);
    let m = &scan.matches[0];
    let flagged: Vec<&Player> = m.enemies.iter().filter(|p| p.is_me).collect();
    assert_eq!(flagged.len(), 1);
    assert_eq!(flagged[0].name, "敌人甲");
    assert!(!m.allies.iter().any(|p| p.is_me), "原来的自己应被取消标记");
}

#[test]
fn me_resolution_priority_and_errors() {
    let scan = logparse::scan_log(&sample_log());
    // guid 精确
    assert_eq!(selection::resolve_me(&scan.matches, "b2").unwrap(), "b2");
    // 昵称精确
    assert_eq!(
        selection::resolve_me(&scan.matches, "队友丁").unwrap(),
        "b2"
    );
    // 昵称包含（唯一）
    assert_eq!(selection::resolve_me(&scan.matches, "队友").unwrap(), "b2");
    // 昵称包含但命中多个 → 应报错并给出候选
    let err = selection::resolve_me(&scan.matches, "敌人").unwrap_err();
    assert!(err.contains("模糊匹配到 2"), "实际: {err}");
    // 找不到 → Err
    assert!(selection::resolve_me(&scan.matches, "查无此人").is_err());
    // 空 → Err
    assert!(selection::resolve_me(&scan.matches, "  ").is_err());
}

#[test]
fn empty_or_garbage_log_yields_no_matches() {
    assert!(logparse::scan_log("").matches.is_empty());
    assert!(logparse::scan_log("随便写点什么\n[坏的时间戳] xxx")
        .matches
        .is_empty());
}

#[test]
fn me_label_contains_name_and_guid_prefix() {
    let scan = logparse::scan_log(&sample_log());
    let label = selection::me_label(&scan.matches, "me");
    assert!(label.contains('我'));
    assert!(label.contains("me"));
}
