//! 数据模型：整个项目的核心类型都在这里。
//!
//! * [`Player`]——局内一名玩家。前几项分数来自 `combat_info.players_info`，
//!   `group_guid` 用于车队识别；`is_supai` / `lose3_prob` / `proto_group` / `huiliu`
//!   来自 `fuli_exp_parm` 实验分组；`is_me` 由 [`crate::selection::apply_me`] 写入（报表只读它）。
//! * [`Match`]——一局。按「服务器档案 / 局内身份 / 时间线 / 网络 / 体验」分组，
//!   字段在 [`crate::logparse::scan_text`] 里填充。
//! * [`Conn`]——一次建链/重连记录，带 `date`（跨文件合并按 `(date, secs)` 归属到局）。
//! * [`NetStat`] / [`FpsStat`]——KCP 卡顿与加载阶段的帧率聚合。
//!
//! 改字段前先看 `docs/ARCHITECTURE.md` 的数据流与「日志事件 → 字段」对照表。

// ───────────────────────────── 数据模型 ─────────────────────────────

#[derive(Debug, Clone)]
pub struct Player {
    pub guid: String,
    pub name: String,
    pub is_robot: bool,
    pub rank_level: Option<f64>,
    pub rank_score: Option<f64>,
    pub match_score: Option<f64>,
    pub model_rank_elo: Option<f64>,
    pub amended_score: Option<f64>,

    // —— 组队：group_guid 相同 = 同一车队/双排 ——
    pub group_guid: String,
    // —— 实验分组（服务器下发的 fuli_exp_parm）——
    pub is_supai: Option<bool>,
    pub fixed_ai_faction: Option<i64>,
    pub lose3_prob: f64,
    pub proto_group: Option<i64>,
    pub huiliu: Option<bool>,
    // —— 是不是「我」——
    pub is_me: bool,
}

impl Player {
    /// 实验组缩写：S=supai 组 / L=连败补偿组(3lose>0) / H=回流 / P<n>=fuli_proto_exp 组
    pub fn exp_tags(&self) -> String {
        if self.is_robot {
            return "—".to_string();
        }
        let mut t = String::new();
        if self.is_supai == Some(true) {
            t.push('S');
        }
        if self.lose3_prob > 0.0 {
            t.push('L');
        }
        if self.huiliu == Some(true) {
            t.push('H');
        }
        if let Some(g) = self.proto_group {
            t.push_str(&format!("P{g}"));
        }
        if t.is_empty() {
            "—".to_string()
        } else {
            t
        }
    }

    pub fn elo(&self) -> Option<f64> {
        self.model_rank_elo.filter(|v| *v > 0.0)
    }
}

impl Player {
    pub fn rated(&self) -> bool {
        !self.is_robot
    }
}

#[derive(Default, Debug, Clone)]
pub struct NetStat {
    pub count: usize,
    pub total_ms: f64,
    pub max_ms: f64,
    pub rtt_sum: f64,
    pub rtt_n: usize,
    pub rtt_max: f64,
}

#[derive(Debug, Clone)]
pub struct FpsStat {
    pub avg: f64,
    pub med: f64,
    pub longest: f64,
    pub jank: f64,
    pub freeze: f64,
}

#[derive(Debug, Clone)]
pub struct Conn {
    pub time: String,
    pub secs: f64,
    /// 该连接所属日志的日期（YYYY-MM-DD）；多文件合并时用于归属判定
    pub date: String,
    pub from: String,
    pub to: String,
}

#[derive(Debug, Clone)]
pub struct Match {
    pub seq: usize,
    pub time: String,
    pub secs: f64,
    pub end_secs: f64,

    // —— 服务器档案 ——
    pub cid: String,
    pub subid: String,
    pub server_name: String,
    pub battle_ip: String,
    #[allow(dead_code)]
    pub gate_ip: String,
    pub gate_port: String,
    pub map_name: String,
    pub match_id: String,
    /// 全局唯一的对局 id，用于多文件合并去重
    pub map_guid: String,
    /// 该局来自哪个日志文件
    pub source: String,
    /// 日志日期（YYYY-MM-DD），用于跨文件排序
    pub date: String,
    pub nat_map: Vec<(String, String)>, // (节点名, ip:port)

    // —— 局内身份 ——
    pub my_guid: String,
    pub allies: Vec<Player>,
    pub enemies: Vec<Player>,
    pub ally_faction: usize,
    pub this_faction: Option<i64>,

    // —— 时间线 ——
    pub over_time: Option<String>,
    pub over_time_secs: Option<f64>,
    pub duration_secs: Option<f64>,
    pub load_secs: Option<f64>,
    pub win: Option<bool>,
    pub hero_id: Option<String>,
    pub bans: Vec<String>,

    // —— 网络 ——
    pub connects: Vec<Conn>,
    pub reconnect_targets: Vec<Conn>,
    pub close_reasons: Vec<String>,
    pub close_normal: usize,
    pub net: NetStat,
    pub use_kcp: bool,
    pub local_ip: String,
    pub network: String,

    // —— 体验 ——
    pub fps: Option<FpsStat>,
    pub thermal_max: Option<i64>,
    pub signals: Option<i64>,
    pub quick_chat: Vec<(String, i64)>,
    pub surrender_rounds: usize,
    /// 投降投票最高票数
    pub surrender_max_votes: Option<i64>,

    // —— 匹配阶段 ——
    /// 从点「开始匹配」到匹配成功的等待秒数
    pub match_wait_secs: Option<f64>,
    /// 本次匹配期间取消匹配的次数
    pub match_cancels: usize,

    // —— 局内交流 ——
    /// 打字发言条数 / 总字数（不含信号与快捷语）
    pub type_msgs: usize,
    pub type_chars: usize,
}

impl Match {
    pub fn is_ai_game(&self) -> bool {
        !self.enemies.is_empty() && self.enemies.iter().all(|p| p.is_robot)
    }

    pub fn primary_conn(&self) -> Option<&Conn> {
        self.connects.first()
    }
}
