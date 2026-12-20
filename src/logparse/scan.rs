//! 单份日志文本 -> 对局匹配数据（`Match` / `Conn`），日志事件识别都在这里。
//!
//! # 数据流
//! 1. 逐行扫描，按时间戳前缀取出 `time` / `secs`；
//! 2. 用一串 `else if line.contains(...)` 识别各类事件，先收进临时 Vec；
//! 3. 以 `CombatGameStart` 记录切出每局，再把事件按时间窗口关联到对应局。
//!
//! # 新增一种事件时
//! 1. 在顶部 `let mut xxx: Vec<...>` 建收集器；
//! 2. 在 if/else-if 链里匹配日志行并 push；
//! 3. 在「关联每条事件到对局窗口」部分按 `in_window(secs)` / `in_net(secs)` 归到局；
//! 4. 若需要跨局信息（如匹配等待），参考 `match_successes` 的写法；
//! 5. 给 `Match` 加字段（model.rs），在报表里展示（report/*），并补测试。
//!
//! 窗口口径：`in_window` = 本局开始 → 下一局开始；`in_net` = 本局开始 → 结束 + 15s
//! （`stuck_data` 在结束后 6–10 秒才上报）。

use std::collections::HashSet;

use crate::model::*;
use crate::pyval::{parse_literal, Val};
use crate::util::*;

use super::ScanResult;

type Monitor = (Rec, Option<i64>, Vec<(String, i64)>);

pub struct RawCombat {
    pub time: String,
    pub secs: f64,
    pub val: Val,
    pub my_guid: String,
}

pub struct Rec {
    pub secs: f64,
    pub time: String,
    #[allow(dead_code)]
    pub text: String,
}

pub fn parse_combat(line: &str, time: &str, secs: f64) -> Option<RawCombat> {
    let body = extract_after(line, "combat_info:")?;
    let val = parse_literal(body).ok()?;

    let my_guid = line
        .find("CombatGameStart, player:")
        .and_then(|i| {
            let rest = &line[i + "CombatGameStart, player:".len()..];
            rest.split(',').next()
        })
        .unwrap_or("")
        .trim()
        .to_string();

    Some(RawCombat {
        time: time.to_string(),
        secs,
        val,
        my_guid,
    })
}

pub fn build_players(val: &Val, my_guid: &str) -> (Vec<Vec<String>>, Vec<Player>) {
    let mut factions: Vec<Vec<String>> = Vec::new();
    if let Some(fp) = val.get("faction_players").and_then(|v| v.as_list()) {
        for fac in fp {
            let ids = fac
                .as_list()
                .map(|l| {
                    l.iter()
                        .filter_map(|x| x.as_str().map(|s| s.to_string()))
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            factions.push(ids);
        }
    }

    let players_info = val.get("players_info");
    let mut players: Vec<Player> = Vec::new();
    for fac in &factions {
        for guid in fac {
            let info = players_info
                .and_then(|pi| pi.get(guid))
                .cloned()
                .unwrap_or(Val::Null);
            let fe = info.get("fuli_exp_parm");
            let five = fe.and_then(|v| v.get("5v0"));
            let fu = fe.and_then(|v| v.get("fuwen_fuli"));
            players.push(Player {
                guid: guid.clone(),
                name: info.str_or("name", guid),
                is_robot: info.bool_or("is_robot", false),
                rank_level: info.num_or("rank_level"),
                rank_score: info.num_or("rank_score"),
                match_score: info.num_or("match_score"),
                model_rank_elo: info.num_or("model_rank_elo"),
                amended_score: info.num_or("amended_score"),
                group_guid: info.str_or("group_guid", ""),
                is_supai: five
                    .and_then(|v| v.get("is_supai"))
                    .and_then(|v| v.as_bool()),
                fixed_ai_faction: five
                    .and_then(|v| v.get("fixed_ai_faction"))
                    .and_then(|v| v.as_num())
                    .map(|x| x as i64),
                lose3_prob: fu
                    .and_then(|v| v.get("xingming_ai_3lose_prob"))
                    .and_then(|v| v.as_num())
                    .unwrap_or(0.0),
                proto_group: fe
                    .and_then(|v| v.get("fuli_proto_exp"))
                    .and_then(|v| v.get("group"))
                    .and_then(|v| v.as_num())
                    .map(|x| x as i64),
                huiliu: info.get("is_in_huiliu_180").and_then(|v| v.as_bool()),
                is_me: guid == my_guid,
            });
        }
    }
    (factions, players)
}

/// 单块文本收集到的事件集合。并行扫描时每块各自收集一份，再按块顺序合并。
#[derive(Default)]
struct Collected {
    combats: Vec<RawCombat>,
    gameovers: Vec<Rec>,
    results: Vec<(Rec, bool)>,
    picks: Vec<(Rec, String)>,
    caches: Vec<(Rec, String)>,
    bans: Vec<(Rec, String)>,
    conns: Vec<Conn>,
    reconnect_reqs: Vec<Conn>,
    closes: Vec<(Rec, String)>,
    stuck: Vec<(Rec, f64, f64, f64)>,
    fps: Vec<(Rec, FpsStat)>,
    thermals: Vec<(Rec, i64)>,
    load_starts: Vec<Rec>,
    load_finishes: Vec<Rec>,
    surrogate_rounds: Vec<Rec>,
    monitors: Vec<Monitor>,
    this_faction: Vec<(Rec, i64)>,
    match_starts: Vec<Rec>,
    match_successes: Vec<(Rec, String)>,
    match_cancels: Vec<Rec>,
    type_events: Vec<(Rec, usize)>,
    surrender_totals: Vec<(Rec, i64)>,
    problems: Vec<String>,
    use_kcp: bool,
    local_ip: String,
    network: String,
}

impl Collected {
    /// 把 `other` 的收集结果并入当前（保持事件按块顺序排列；标量取「先出现者」）。
    fn merge(&mut self, other: Collected) {
        self.combats.extend(other.combats);
        self.gameovers.extend(other.gameovers);
        self.results.extend(other.results);
        self.picks.extend(other.picks);
        self.caches.extend(other.caches);
        self.bans.extend(other.bans);
        self.conns.extend(other.conns);
        self.reconnect_reqs.extend(other.reconnect_reqs);
        self.closes.extend(other.closes);
        self.stuck.extend(other.stuck);
        self.fps.extend(other.fps);
        self.thermals.extend(other.thermals);
        self.load_starts.extend(other.load_starts);
        self.load_finishes.extend(other.load_finishes);
        self.surrogate_rounds.extend(other.surrogate_rounds);
        self.monitors.extend(other.monitors);
        self.this_faction.extend(other.this_faction);
        self.match_starts.extend(other.match_starts);
        self.match_successes.extend(other.match_successes);
        self.match_cancels.extend(other.match_cancels);
        self.type_events.extend(other.type_events);
        self.surrender_totals.extend(other.surrender_totals);
        self.problems.extend(other.problems);
        self.use_kcp |= other.use_kcp;
        if self.local_ip.is_empty() {
            self.local_ip = other.local_ip;
        }
        if self.network.is_empty() {
            self.network = other.network;
        }
    }
}

/// 逐行扫描一块文本，收集所有事件（不做对局组装与归属）。
/// `date` 是整个文件的日期（由 [`detect_date`] 一次性算出），每块的 `Conn.date` 都用它。
fn collect_events(text: &str, date: &str) -> Collected {
    let mut combats: Vec<RawCombat> = Vec::new();
    let mut gameovers: Vec<Rec> = Vec::new();
    let mut results: Vec<(Rec, bool)> = Vec::new();
    let mut picks: Vec<(Rec, String)> = Vec::new();
    let mut caches: Vec<(Rec, String)> = Vec::new();
    let mut bans: Vec<(Rec, String)> = Vec::new();
    let mut conns: Vec<Conn> = Vec::new();
    let mut reconnect_reqs: Vec<Conn> = Vec::new();
    let mut closes: Vec<(Rec, String)> = Vec::new();
    let mut stuck: Vec<(Rec, f64, f64, f64)> = Vec::new(); // (rec, ms, avg_rtt, max_rtt)
    let mut fps: Vec<(Rec, FpsStat)> = Vec::new();
    let mut thermals: Vec<(Rec, i64)> = Vec::new();
    let mut load_starts: Vec<Rec> = Vec::new();
    let mut load_finishes: Vec<Rec> = Vec::new();
    let mut surrogate_rounds: Vec<Rec> = Vec::new();
    let mut monitors: Vec<Monitor> = Vec::new();
    let mut this_faction: Vec<(Rec, i64)> = Vec::new();
    // 匹配阶段：开始匹配 / 匹配成功(带 map_guid) / 取消匹配
    let mut match_starts: Vec<Rec> = Vec::new();
    let mut match_successes: Vec<(Rec, String)> = Vec::new();
    let mut match_cancels: Vec<Rec> = Vec::new();
    // 局内打字发言（条数 + 字数）
    let mut type_events: Vec<(Rec, usize)> = Vec::new();
    // 投降投票（total 票数）
    let mut surrender_totals: Vec<(Rec, i64)> = Vec::new();
    let mut problems: Vec<String> = Vec::new();
    let mut use_kcp = false;
    let mut local_ip = String::new();
    let mut network = String::new();

    for line in text.lines() {
        let (time, secs) = match (line.strip_prefix('['), line.find(']')) {
            (Some(_), Some(end)) if end >= 12 => {
                let t = &line[1..end];
                match hms_to_secs(t) {
                    Some(s) => (t.to_string(), s),
                    None => continue,
                }
            }
            _ => continue,
        };

        if line.contains("Recieve CombatGameStart") {
            match parse_combat(line, &time, secs) {
                Some(rc) => combats.push(rc),
                None => problems.push(format!("{time} 的 CombatGameStart 记录解析失败")),
            }
        } else if line.contains("GameOverTask_ClearWork") {
            gameovers.push(Rec {
                secs,
                time,
                text: line.to_string(),
            });
        } else if line.contains("music state is [scoreboard_victory]") {
            results.push((
                Rec {
                    secs,
                    time,
                    text: line.to_string(),
                },
                true,
            ));
        } else if line.contains("music state is [scoreboard_defeat]") {
            results.push((
                Rec {
                    secs,
                    time,
                    text: line.to_string(),
                },
                false,
            ));
        } else if line.contains("Request SelectHero hero_id=") && line.contains("is_confirm=True") {
            if let Some(rest) = extract_after(line, "Request SelectHero hero_id=") {
                let id: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
                if !id.is_empty() {
                    picks.push((
                        Rec {
                            secs,
                            time,
                            text: line.to_string(),
                        },
                        id,
                    ));
                }
            }
        } else if line.contains("Request BanHero hero_id=") && line.contains("is_confirm=True") {
            if let Some(rest) = extract_after(line, "Request BanHero hero_id=") {
                let id: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
                if !id.is_empty() {
                    bans.push((
                        Rec {
                            secs,
                            time,
                            text: line.to_string(),
                        },
                        id,
                    ));
                }
            }
        } else if line.contains("write file failed,hero_id") {
            if let Some(pos) = line.find("hero_id") {
                let id: String = line[pos + 7..]
                    .trim_start_matches([' ', '='])
                    .chars()
                    .take_while(|c| c.is_ascii_digit())
                    .collect();
                if !id.is_empty() {
                    caches.push((
                        Rec {
                            secs,
                            time,
                            text: line.to_string(),
                        },
                        id,
                    ));
                }
            }
        } else if line.contains("async_connect to ") {
            if let Some(addr) = word_after(line, "async_connect to ", &[' ', '\n']) {
                conns.push(Conn {
                    time: time.clone(),
                    secs,
                    date: date.to_string(),
                    from: "客户端".to_string(),
                    to: addr,
                });
            }
        } else if line.contains("send reconnect_server request to (") {
            // send reconnect_server request to ('14.17.58.62', 23428)
            if let Some(rest) = extract_after(line, "request to (") {
                let ip = rest
                    .trim_start_matches('(')
                    .trim_start_matches('\'')
                    .split('\'')
                    .next()
                    .unwrap_or("");
                let port: String = rest
                    .split(',')
                    .nth(1)
                    .map(|p| p.trim().trim_end_matches(')').to_string())
                    .unwrap_or_default();
                if !ip.is_empty() {
                    conns.push(Conn {
                        time: time.clone(),
                        secs,
                        date: date.to_string(),
                        from: "重连请求".to_string(),
                        to: format!("{ip}:{port}"),
                    });
                    reconnect_reqs.push(Conn {
                        time: time.clone(),
                        secs,
                        date: date.to_string(),
                        from: "重连".to_string(),
                        to: format!("{ip}:{port}"),
                    });
                }
            }
        } else if line.contains("close_connection with reason: ") {
            if let Some(r) = word_after(line, "close_connection with reason: ", &[' ', '\n']) {
                closes.push((
                    Rec {
                        secs,
                        time,
                        text: line.to_string(),
                    },
                    r,
                ));
            }
        } else if line.contains("stuck_data:") {
            if let Some(body) = extract_after(line, "stuck_data:") {
                if let Ok(v) = parse_literal(body) {
                    let ms = v.num_or("stuck_time").unwrap_or(0.0);
                    let avg = v.num_or("avg_rtt").unwrap_or(0.0);
                    let max = v.num_or("max_rtt").unwrap_or(0.0);
                    stuck.push((
                        Rec {
                            secs,
                            time: time.clone(),
                            text: line.to_string(),
                        },
                        ms,
                        avg,
                        max,
                    ));
                }
            }
        } else if line.contains("PreloadFpsStat avg=") {
            let stat = FpsStat {
                avg: num_after(line, "avg=").unwrap_or(0.0),
                med: num_after(line, "med=").unwrap_or(0.0),
                longest: num_after(line, "longest=").unwrap_or(0.0),
                jank: num_after(line, "jank=").unwrap_or(0.0),
                freeze: num_after(line, "freeze=").unwrap_or(0.0),
            };
            fps.push((
                Rec {
                    secs,
                    time,
                    text: line.to_string(),
                },
                stat,
            ));
        } else if line.contains("OnThermalStateDidChange, new_thermal_state:") {
            if let Some(n) = num_after(line, "new_thermal_state:") {
                thermals.push((
                    Rec {
                        secs,
                        time,
                        text: line.to_string(),
                    },
                    n as i64,
                ));
            }
        } else if line.contains("NotifyStartLoading") {
            load_starts.push(Rec {
                secs,
                time: time.clone(),
                text: line.to_string(),
            });
            if let Some(f) = num_after(line, "this_faction:") {
                this_faction.push((
                    Rec {
                        secs,
                        time,
                        text: line.to_string(),
                    },
                    f as i64,
                ));
            }
        } else if line.contains("_NotifyFinishLoad") {
            load_finishes.push(Rec {
                secs,
                time,
                text: line.to_string(),
            });
        } else if line.contains("EventOnPlayerStartMatchStart") {
            match_starts.push(Rec {
                secs,
                time: time.clone(),
                text: line.to_string(),
            });
        } else if line.contains("MatchSuccess") && line.contains("player_match_logic.py") {
            if let Some(pos) = line.find("map_guid:") {
                let guid: String = line[pos + 9..]
                    .chars()
                    .take_while(|c| c.is_ascii_hexdigit())
                    .collect();
                match_successes.push((
                    Rec {
                        secs,
                        time: time.clone(),
                        text: line.to_string(),
                    },
                    guid,
                ));
            }
        } else if line.contains("CancelMatch") && line.contains("send request succ") {
            match_cancels.push(Rec {
                secs,
                time: time.clone(),
                text: line.to_string(),
            });
        } else if line.contains("OnInputConfirmed input_length=") {
            if let Some(n) = num_after(line, "input_length=") {
                if n > 0.0 {
                    type_events.push((
                        Rec {
                            secs,
                            time: time.clone(),
                            text: line.to_string(),
                        },
                        n as usize,
                    ));
                }
            }
        } else if line.contains("NotifySomeoneSurrender") {
            if let Some(n) = num_after(line, "total=") {
                surrender_totals.push((
                    Rec {
                        secs,
                        time: time.clone(),
                        text: line.to_string(),
                    },
                    n as i64,
                ));
            }
        } else if line.contains("InitSurrenderUI") {
            surrogate_rounds.push(Rec {
                secs,
                time,
                text: line.to_string(),
            });
        } else if line.contains("ACTION_MONITOR_GAME_OVER") {
            if let Some(body) = extract_after(line, "ACTION_MONITOR_GAME_OVER===============") {
                if let Ok(v) = parse_literal(body) {
                    let signals = v
                        .get("BATTLE_SIGNAL")
                        .and_then(|b| b.num_or("common_msg"))
                        .map(|x| x as i64);
                    let mut qc: Vec<(String, i64)> = Vec::new();
                    if let Some(Val::Dict(items)) = v.get("QUICK_CHAT") {
                        for (k, vv) in items {
                            if let Some(n) = vv.as_num() {
                                qc.push((k.clone(), n as i64));
                            }
                        }
                    }
                    monitors.push((
                        Rec {
                            secs,
                            time,
                            text: line.to_string(),
                        },
                        signals,
                        qc,
                    ));
                }
            }
        }

        // 客户端设备信息（只取一次）
        if local_ip.is_empty() {
            if let Some(ip) = word_after(line, "'ip': ('", &['\'']) {
                if ip.starts_with(|c: char| c.is_ascii_digit()) {
                    local_ip = ip;
                }
            }
        }
        if network.is_empty() {
            if let Some(n) = word_after(line, "'network': '", &['\'']) {
                network = n;
            }
        }
        if !use_kcp && line.contains("'use_kcp': True") {
            use_kcp = true;
        }
    }
    Collected {
        combats,
        gameovers,
        results,
        picks,
        caches,
        bans,
        conns,
        reconnect_reqs,
        closes,
        stuck,
        fps,
        thermals,
        load_starts,
        load_finishes,
        surrogate_rounds,
        monitors,
        this_faction,
        match_starts,
        match_successes,
        match_cancels,
        type_events,
        surrender_totals,
        problems,
        use_kcp,
        local_ip,
        network,
    }
}

/// 带来源名的扫描：source 会写进每局，用于多文件合并
pub fn scan_text(text: &str, source: &str) -> ScanResult {
    let date = detect_date(text);
    finish_scan(collect_events(text, &date), &date, source)
}

/// 并行扫描：把文本按行边界切成若干块交给多线程收集事件，再按块顺序合并后统一组装。
///
/// 结果与 [`scan_text`] 完全一致（事件顺序、归属、标量标记都按块顺序合并）；
/// 文本较小、单核或只有一块时自动退化为单线程。
pub fn scan_text_parallel(text: &str, source: &str) -> ScanResult {
    let threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1);
    let chunks = split_line_chunks(text, threads, 256 * 1024);
    if chunks.len() <= 1 {
        return scan_text(text, source);
    }
    let date = detect_date(text);

    let mut parts: Vec<Option<Collected>> = (0..chunks.len()).map(|_| None).collect();
    std::thread::scope(|scope| {
        let handles: Vec<_> = chunks
            .iter()
            .map(|chunk| {
                let date = &date;
                scope.spawn(move || collect_events(chunk, date))
            })
            .collect();
        for (slot, h) in parts.iter_mut().zip(handles) {
            *slot = h.join().ok();
        }
    });

    // 某块线程 panic 的话退回单线程，保证结果完整而不是悄悄丢数据
    if parts.iter().any(|p| p.is_none()) {
        return scan_text(text, source);
    }
    let mut merged = Collected::default();
    for p in parts {
        merged.merge(p.unwrap());
    }
    finish_scan(merged, &date, source)
}

/// 把文本按行边界切成最多 `threads` 块；每块至少 `min_chunk` 字节才值得并行。
fn split_line_chunks(text: &str, threads: usize, min_chunk: usize) -> Vec<&str> {
    let threads = threads.max(1);
    if threads == 1 || text.len() < min_chunk * 2 {
        return vec![text];
    }
    let bytes = text.as_bytes();
    let mut chunks = Vec::new();
    let mut start = 0usize;
    for k in 1..threads {
        let target = text.len() * k / threads;
        if target <= start {
            continue;
        }
        // 找到 target 之后的下一个换行，按整行切分（不会切开 UTF-8 字符）
        let mut i = target;
        while i < bytes.len() && bytes[i] != b'\n' {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        let end = i + 1;
        if end > start {
            chunks.push(&text[start..end]);
            start = end;
        }
    }
    if start < text.len() {
        chunks.push(&text[start..]);
    }
    chunks
}

/// 组装对局并把事件归属到各局（单块结果与并行合并结果都走这里）。
fn finish_scan(collected: Collected, date: &str, source: &str) -> ScanResult {
    let Collected {
        mut combats,
        gameovers,
        results,
        picks,
        caches,
        bans,
        conns,
        reconnect_reqs,
        closes,
        stuck,
        fps,
        thermals,
        load_starts,
        load_finishes,
        surrogate_rounds,
        monitors,
        this_faction,
        match_starts,
        match_successes,
        match_cancels,
        type_events,
        surrender_totals,
        mut problems,
        use_kcp,
        local_ip,
        network,
    } = collected;

    // ── 组装对局 ──
    combats.sort_by(|a, b| a.secs.partial_cmp(&b.secs).unwrap());
    let mut matches: Vec<Match> = Vec::new();

    for (i, rc) in combats.iter().enumerate() {
        let val = &rc.val;
        let (factions, players) = build_players(val, &rc.my_guid);
        if factions.is_empty() {
            problems.push(format!("{} 的 combat_info 缺少 faction_players", rc.time));
            continue;
        }

        let ally_idx = factions
            .iter()
            .position(|fac| fac.iter().any(|g| g == &rc.my_guid))
            .unwrap_or(0);

        let mut cursor = 0usize;
        let mut buckets: Vec<Vec<Player>> = Vec::new();
        for fac in &factions {
            let take = fac.len();
            buckets.push(players[cursor..cursor + take].to_vec());
            cursor += take;
        }
        let allies = buckets.get(ally_idx).cloned().unwrap_or_default();
        let enemies = buckets
            .iter()
            .enumerate()
            .filter(|(j, _)| *j != ally_idx)
            .flat_map(|(_, v)| v.clone())
            .collect::<Vec<_>>();

        let mut nat_map: Vec<(String, String)> = Vec::new();
        if let Some(Val::Dict(items)) = val.get("nat_map") {
            for (k, v) in items {
                if let Some(addr) = v.as_str() {
                    nat_map.push((k.clone(), addr.to_string()));
                }
            }
        }

        let end_secs = combats.get(i + 1).map(|n| n.secs).unwrap_or(f64::INFINITY);

        matches.push(Match {
            seq: matches.len() + 1,
            time: rc.time.clone(),
            secs: rc.secs,
            end_secs,
            cid: val.str_or("cid", "?"),
            subid: val
                .num_or("subid")
                .map(|n| format!("{}", n as i64))
                .unwrap_or_else(|| "—".into()),
            server_name: val.str_or("server_name", "?"),
            battle_ip: val.str_or("mid", "?"),
            gate_ip: val.str_or("gate_ip", "?"),
            gate_port: val
                .num_or("gate_port")
                .map(|n| format!("{}", n as i64))
                .unwrap_or_else(|| "—".into()),
            map_name: val.str_or("map_name", "?"),
            map_guid: val.str_or("map_guid", ""),
            source: source.to_string(),
            date: date.to_string(),
            match_id: val
                .num_or("match_id")
                .map(|n| format!("{}", n as i64))
                .unwrap_or_else(|| "—".into()),
            nat_map,
            my_guid: rc.my_guid.clone(),
            allies,
            enemies,
            ally_faction: ally_idx + 1,
            this_faction: None,
            over_time: None,
            over_time_secs: None,
            duration_secs: None,
            load_secs: None,
            win: None,
            hero_id: None,
            bans: Vec::new(),
            connects: Vec::new(),
            reconnect_targets: Vec::new(),
            close_reasons: Vec::new(),
            close_normal: 0,
            net: NetStat::default(),
            use_kcp,
            local_ip: local_ip.clone(),
            network: network.clone(),
            fps: None,
            thermal_max: None,
            signals: None,
            quick_chat: Vec::new(),
            surrender_rounds: 0,
            surrender_max_votes: None,
            match_wait_secs: None,
            match_cancels: 0,
            type_msgs: 0,
            type_chars: 0,
        });
    }

    // ── 关联每条事件到对局窗口 ──
    let mut used_caches: HashSet<u64> = HashSet::new();

    for mi in 0..matches.len() {
        let (start, end) = (matches[mi].secs, matches[mi].end_secs);

        let in_window = |s: f64| s > start && s < end;

        // 本局结束时刻（用于划网络窗口）——必须在定义 in_net 之前算出来
        let over_secs = gameovers.iter().find(|r| in_window(r.secs)).map(|r| r.secs);

        // 网络事件窗口：本局结束 +15s。stuck_data / close_connection 都在结束后 ~10s 内上报，
        // 而「回大厅」的重连（如 20:38:20）在 90s 之后，必须排除。
        let net_end = match over_secs {
            Some(o) => o + 15.0,
            None => end,
        };
        let in_net = |s: f64| s > start - 2.0 && s < net_end;

        // 结束 / 胜负
        if let Some(go) = gameovers.iter().find(|r| in_window(r.secs)) {
            matches[mi].over_time = Some(go.time.clone());
            matches[mi].over_time_secs = Some(go.secs);
            matches[mi].duration_secs = Some(go.secs - start);
        }
        if let Some((r, w)) = results.iter().find(|(r, _)| in_window(r.secs)) {
            matches[mi].win = Some(*w);
            if matches[mi].over_time.is_none() {
                matches[mi].over_time = Some(r.time.clone());
            }
        }

        // 阵营号
        if let Some((_, f)) = this_faction.iter().find(|(r, _)| in_window(r.secs)) {
            matches[mi].this_faction = Some(*f);
        }

        // 加载耗时
        let ls = load_starts.iter().find(|r| in_window(r.secs));
        if let Some(ls) = ls {
            if let Some(lf) = load_finishes
                .iter()
                .find(|r| r.secs >= ls.secs && r.secs < end)
            {
                matches[mi].load_secs = Some(lf.secs - ls.secs);
            }
        }

        // 英雄：优先本局 WriteCache
        for (r, id) in caches.iter() {
            if r.secs >= start && r.secs - start < 180.0 && used_caches.insert(r.secs.to_bits()) {
                matches[mi].hero_id = Some(id.clone());
                break;
            }
        }
        if matches[mi].hero_id.is_none() {
            let lower = if mi == 0 {
                f64::NEG_INFINITY
            } else {
                gameovers
                    .iter()
                    .filter(|r| r.secs > matches[mi - 1].secs && r.secs < start)
                    .map(|r| r.secs)
                    .next()
                    .unwrap_or(f64::NEG_INFINITY)
            };
            if let Some((_, id)) = picks
                .iter()
                .rev()
                .find(|(r, _)| r.secs > lower && r.secs <= start && start - r.secs < 1800.0)
            {
                matches[mi].hero_id = Some(id.clone());
            }
        }

        // Ban 位
        let mut seen_ban: HashSet<String> = HashSet::new();
        for (r, id) in bans.iter() {
            if r.secs >= start && r.secs < end && seen_ban.insert(id.clone()) {
                matches[mi].bans.push(id.clone());
            }
        }

        // 本局「合法目标」：战斗服自身 + 它的中继节点
        let battle_addr = format!("{}:{}", matches[mi].battle_ip, matches[mi].gate_port);
        let mut valid_addrs: Vec<String> = vec![battle_addr.clone()];
        for (_, v) in matches[mi].nat_map.iter() {
            if !v.contains(':') || v.matches(':').count() > 1 {
                continue; // 跳过 IPv6
            }
            valid_addrs.push(v.clone());
        }

        // 建链：只保留目标属于本局的记录，且限开局后 5 分钟内
        matches[mi].connects = conns
            .iter()
            .filter(|c| {
                c.secs >= start - 2.0 && c.secs <= start + 300.0 && valid_addrs.contains(&c.to)
            })
            .cloned()
            .collect();

        // 重连：目标必须是本局的战斗服或中继
        matches[mi].reconnect_targets = reconnect_reqs
            .iter()
            .filter(|c| in_net(c.secs) && valid_addrs.contains(&c.to))
            .cloned()
            .collect();

        // 断连：区分正常（DoDisconnect）与异常
        for (r, reason) in closes.iter() {
            if in_net(r.secs) {
                if reason == "DoDisconnect" {
                    matches[mi].close_normal += 1;
                } else {
                    matches[mi]
                        .close_reasons
                        .push(format!("{reason}@{}", r.time));
                }
            }
        }

        // 网络卡顿
        for (r, ms, avg, max) in stuck.iter() {
            if in_net(r.secs) {
                matches[mi].net.count += 1;
                matches[mi].net.total_ms += ms;
                matches[mi].net.max_ms = matches[mi].net.max_ms.max(*ms);
                matches[mi].net.rtt_sum += avg;
                matches[mi].net.rtt_n += 1;
                matches[mi].net.rtt_max = matches[mi].net.rtt_max.max(*max);
            }
        }

        // 帧率
        if let Some((_, f)) = fps.iter().find(|(r, _)| in_window(r.secs)) {
            matches[mi].fps = Some(f.clone());
        }

        // 热状态峰值
        let t = thermals
            .iter()
            .filter(|(r, _)| in_window(r.secs))
            .map(|(_, v)| *v)
            .max();
        matches[mi].thermal_max = t;

        // 信号 / 快捷语
        if let Some((_, sig, qc)) = monitors.iter().find(|(r, _, _)| in_window(r.secs)) {
            matches[mi].signals = *sig;
            matches[mi].quick_chat = qc.clone();
        }

        // 投降轮次 / 最高票数
        matches[mi].surrender_rounds = surrogate_rounds
            .iter()
            .filter(|r| in_window(r.secs))
            .count();
        matches[mi].surrender_max_votes = surrender_totals
            .iter()
            .filter(|(r, _)| in_window(r.secs))
            .map(|(_, n)| *n)
            .max();

        // 打字发言（条数 / 总字数）
        for (r, n) in type_events.iter() {
            if in_window(r.secs) {
                matches[mi].type_msgs += 1;
                matches[mi].type_chars += *n;
            }
        }

        // 匹配阶段：MatchSuccess(本局 map_guid) − 最近一次 StartMatch
        if let Some((succ, _)) = match_successes
            .iter()
            .find(|(r, g)| !g.is_empty() && *g == matches[mi].map_guid && r.secs <= start)
        {
            if let Some(ms) = match_starts
                .iter()
                .filter(|r| r.secs <= succ.secs)
                .max_by(|a, b| a.secs.partial_cmp(&b.secs).unwrap())
            {
                matches[mi].match_wait_secs = Some(succ.secs - ms.secs);
            }
            // 上一次成功匹配之后到本次成功之间的取消次数
            let prev_succ = match_successes
                .iter()
                .filter(|(r, _)| r.secs < succ.secs)
                .map(|(r, _)| r.secs)
                .fold(f64::NEG_INFINITY, f64::max);
            matches[mi].match_cancels = match_cancels
                .iter()
                .filter(|r| r.secs > prev_succ && r.secs <= succ.secs)
                .count();
        }
    }

    ScanResult {
        matches,
        conns,
        problems,
    }
}

/// 从日志里找第一个 `YYYY-MM-DD`（日志的 python 时间戳带完整日期），
/// 找不到则退回空字符串（调用方会按文件名排序）。
fn detect_date(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut i = 0usize;
    while i + 10 <= bytes.len() {
        let w = &bytes[i..i + 10];
        if w[4] == b'-'
            && w[7] == b'-'
            && w[0].is_ascii_digit()
            && w[1].is_ascii_digit()
            && w[2].is_ascii_digit()
            && w[3].is_ascii_digit()
            && w[5].is_ascii_digit()
            && w[6].is_ascii_digit()
            && w[8].is_ascii_digit()
            && w[9].is_ascii_digit()
        {
            if let Ok(s) = std::str::from_utf8(w) {
                if s.starts_with("20") {
                    return s.to_string();
                }
            }
        }
        i += 1;
    }
    String::new()
}
