# 架构与接手指南

> 给下一个维护者（人或模型）看的说明书。目标是 10 分钟内知道：数据从哪来、流到哪去、想改的东西在哪。

## 一分钟跑起来

```powershell
cd paj-match-report
cargo build --release --offline      # 依赖已 vendor，无需联网
.\target\release\paj-match-report.exe --file <日志>
.\target\release\paj-match-report.exe --scan <目录> --brief
cargo test --offline                 # 36 个测试
cargo fmt --all -- --check
cargo clippy --all-targets --offline -- -D warnings
```

## 数据流

```
 日志文件（任意扩展名）
   │  logparse::sniff_file()      只读前 64KB，强/弱特征判定是不是游戏日志（logparse/sniff.rs）
   │  logparse::scan_text()       一个文件 → ScanResult { matches, conns, problems }（logparse/scan.rs）
   ▼
 Vec<Match> + Vec<Conn>
   │  aggregate::merge_matches()  多文件按 map_guid 去重、按 (date, secs) 排序、重编号（aggregate/mod.rs）
   │  aggregate::*                群体统计：S 组对比 / 冻结 / 趋势 / 每日 / 相遇（aggregate/*.rs）
   │  selection::resolve_me()     从 --me 或日志里的本机 guid 找到「我」
   │  selection::apply_me()       把每局里对应玩家标记 is_me
   ▼
 report::render_full()            → String（终端报表；内部调 report/* 的子渲染函数）
```

`main.rs` 只负责把上面这些串起来：解析参数、收集文件（目录扫描走 `discover`，默认发现/读取走 `cli`）、调用库。

## 模块地图

| 路径 | 职责 | 入口 |
|---|---|---|
| `src/main.rs` | CLI 流程：参数循环 → 收集文件 → 解析（多文件并行）→ 合并 → 渲染 | `main()` / `parse_all_files()` |
| `src/cli.rs` | 帮助文本、错误退出、默认日志发现、读文件 | `usage()` / `find_default_log()` / `read_log()` |
| `src/discover.rs` | `--scan` 目录递归扫描（内容嗅探、跳过策略、去重、上限） | `scan_dirs()` |
| `src/logparse/mod.rs` | 日志解析模块门面 + `ScanResult` | `scan_log()` |
| `src/logparse/scan.rs` | 逐行扫描日志、识别事件、按时间窗口关联到局；支持分块并行 | `scan_text()` / `scan_text_parallel()` |
| `src/logparse/sniff.rs` | 内容嗅探（不看扩展名） | `sniff_file()` / `looks_like_game_log()` |
| `src/pyval.rs` | Python 字面量解析器（日志里是 `{'k': 'v'}` 不是 JSON） | `parse_literal()` |
| `src/model.rs` | 核心数据结构：`Player` / `Match` / `Conn` / `NetStat` / `FpsStat` | — |
| `src/aggregate/mod.rs` | 合并去重、`me_in()` | `merge_matches()` |
| `src/aggregate/compare.rs` | S 组 vs 非 S 组胜率 + 双比例 z 检验 | `s_vs_non_s()` |
| `src/aggregate/freeze.rs` | 隐藏分连续不变区间 | `detect_freezes()` |
| `src/aggregate/trends.rs` | 按天/按批分桶 + sparkline | `trends()` / `sparkline()` |
| `src/aggregate/position.rs` | 我 vs 队均/敌均/全桌/敌最弱 | `position()` |
| `src/aggregate/daily.rs` | 每日汇总 | `daily_stats()` |
| `src/aggregate/encounters.rs` | 玩家相遇（队友/对手/胜率） | `encounters()` |
| `src/selection.rs` | 「我」的解析（guid/昵称/模糊）与切换 | `resolve_me()` / `apply_me()` |
| `src/render.rs` | tabled 表格、CJK 宽度、渲染后上色、banner/section | `build_table()` / `tint()` |
| `src/report/mod.rs` | 报表门面：`Meta` / `Extra` / `render_full()` | `render_full()` |
| `src/report/card.rs` | 每局区块：档案卡、10 人明细、车队、个人定位 | `render_match()` |
| `src/report/network.rs` | 战斗服一览、连接清单 | `render_servers()` / `render_connections()` |
| `src/report/summary.rs` | 对局总览、总体统计、分组统计、实验分布、玩家列表 | `render_overview()` 等 |
| `src/report/insights.rs` | S 组对比、冻结、趋势、每日、相遇、扫描摘要 | `render_s_comp()` 等 |
| `src/util.rs` | 格式化、均值 `collect`/`mean`、日志字段提取 | `fmt_*` / `mean()` / `num_after()` |

## 核心数据结构

`Match`（`src/model.rs`）按用途分组，字段全部在 `logparse/scan.rs` 里填充：

- **服务器档案**：`cid` / `subid` / `server_name` / `battle_ip` / `gate_port` / `map_name` / `match_id` / `map_guid` / `nat_map`
- **局内身份**：`my_guid` / `allies` / `enemies` / `ally_faction` / `this_faction`
- **时间线**：`time` / `secs` / `end_secs` / `over_time(_secs)` / `duration_secs` / `load_secs` / `win` / `hero_id` / `bans`
- **网络**：`connects` / `reconnect_targets` / `close_reasons` / `close_normal` / `net` / `use_kcp` / `local_ip` / `network`
- **体验/交流**：`fps` / `thermal_max` / `signals` / `quick_chat` / `surrender_rounds` / `surrender_max_votes` / `type_msgs` / `type_chars`
- **匹配阶段**：`match_wait_secs` / `match_cancels`

`Player`：昵称、真机/人机、段位 `rank_level`、四项分数（`rank_score` / `match_score` / `model_rank_elo` / `amended_score`）、
`group_guid`（车队）、实验组（`is_supai` / `fixed_ai_faction` / `lose3_prob` / `proto_group` / `huiliu`）、`is_me`。

`ScanResult`：`matches: Vec<Match>`、`conns: Vec<Conn>`、`problems: Vec<String>`（非致命解析告警）。

## 日志事件 → 字段 → 代码

都在 `src/logparse/scan.rs` 的 `scan_text()` 里，`line.contains(...)` 关键字匹配：

| 日志事件（关键字） | 结果字段 | 备注 |
|---|---|---|
| `Recieve CombatGameStart` | 一局的基础 + `faction_players` / `players_info` | 对局切分点；`map_guid` 用于去重和匹配关联 |
| `GameOverTask_ClearWork` | `over_time` / `duration_secs` | 对局结束 |
| `music state is [scoreboard_victory/defeat]` | `win` | 结算奖励音效 |
| `NotifyStartLoading` / `_NotifyFinishLoad` | `load_secs` / `this_faction` | 加载耗时 |
| `Request SelectHero` / `BanHero` / `write file failed,hero_id` | `hero_id` / `bans` | 英雄；优先用 `WriteCache` |
| `async_connect to ` / `reconnect_server request to` | `Conn{from,to,date}`、`reconnect_targets` | 连接清单与中继识别 |
| `close_connection with reason:` | `close_reasons` / `close_normal` | `DoDisconnect` 记正常，其余异常 |
| `stuck_data:` | `net.count/total_ms/max_ms/rtt_*` | KCP 卡顿，结束后 6–10s 上报，故用 `in_net` 窗口 |
| `PreloadFpsStat avg=` | `fps` | 加载阶段帧率 / 冻结率 / 最差单帧 |
| `OnThermalStateDidChange` | `thermal_max` | 设备热状态峰值（0–3） |
| `ACTION_MONITOR_GAME_OVER` | `signals` / `quick_chat` | 局内信号、快捷语计数 |
| `InitSurrenderUI` / `NotifySomeoneSurrender` | `surrender_rounds` / `surrender_max_votes` | `total=` 是票数 |
| `EventOnPlayerStartMatchStart` / `MatchSuccess` / `CancelMatch … send request succ` | `match_wait_secs` / `match_cancels` | 按 `map_guid` 关联；取消计数取上次成功之后到本次成功之间 |
| `OnInputConfirmed input_length=N` | `type_msgs` / `type_chars` | 只统计 N>0（N=0 是失焦提交） |

日期探测：`scan_text()` 开头用 `detect_date()` 找日志里第一个 `YYYY-MM-DD`，写入每局 `date` 与每条 `Conn.date`（跨文件排序与归属判定用）。

## 并行解析

解析的瓶颈是逐行 `line.contains` 扫描，两处用多线程：

1. **文件级并行**（`main.rs::parse_all_files`）——当输入有多个文件（`--merge` / `--scan` / `--history`）：
   - `workers = min(available_parallelism, 文件数, 16)` 个线程用 `AtomicUsize` 动态领取下一个文件索引；
   - 每个线程独立 `parse_one_file()`（读文件 → 嗅探 → `scan_text`），结果写进 `Vec<Mutex<Option<ParsedFile>>>` 对应槽位；
   - 主线程按文件原始顺序把结果汇总（`per_file`、`conns`、`problems`），所以输出顺序/内容与串行版一致；
   - 某个文件读失败 / 空文件 / 超 512MB 的处理与串行版相同（`fatal` / `skipped` 标记）。
2. **文件内分块并行**（`logparse/scan.rs::scan_text_parallel`）——只在整个进程只解析 1 个文件、且文件 ≥512KB 时启用（避免与文件级并行嵌套造成线程过度订阅）：
   - 扫描拆成两步：`collect_events(文本块)` 只收集事件 → `finish_scan(collected, date, source)` 再组装对局、按窗口关联；
   - `split_line_chunks()` 按 `目标偏移 → 下一个换行` 把文本切成整行块（不会切到 UTF-8 字符中间）；
   - 每块 `collect_events(块, &date)` 在线程里跑，`Collected::merge()` 按块顺序 `extend` 各 Vec 并合并标量标记（`use_kcp` 取或；`local_ip` / `network` 取最先非空的块）→ 之后走同一个 `finish_scan`；
   - `date` 由整份文本先 `detect_date()` 算一次传进每块，保证各块 `Conn.date` 一致；
   - 某块线程 panic 时退回单线程重扫，不会悄悄丢数据。
3. **线程数**：用 `std::thread`（零新增依赖），无需改 `Cargo.toml`。小文件 / 单核时自动退化单线程。

回归保护：`tests/aggregate.rs::parallel_scan_matches_sequential` 构造 >512KB 日志，
断言 `scan_text_parallel` 与 `scan_text` 的 `matches`（Debug 全字段）、`conns`、`problems` 完全一致，且跨块不丢事件。

实测（本机 12 核）：8 个 3.44MB 日志（27.5MB / 212k 行）解析 174ms → 50ms（约 3.5×），
墙钟 189ms → 61ms；单文件 3.44MB 16ms → 10ms。输出 diff 仅耗时数字与 banner 宽度不同。

## 统计口径（改之前先确认）

- **时间窗口**：`in_window` = 本局开始 → 下一局开始；`in_net` = 本局开始 → 结束 + 15 秒（覆盖 `stuck_data` 的滞后上报，但不把回大厅的重连算进来）。
- **跨日**：多文件合并后，连接归属必须比较 `(date, secs)`，不能只比秒数。
- **均值**：`util::collect` 会排除人机（`is_robot`）和 0 分；`mean` 对空集返回 `None`（显示 `—`）。
- **段位**：数字越小段位越高，不参与「强弱比较」。
- **S 组对比**：只统计真人局；观测单元是「玩家·局」；双比例 z 检验，注明同局玩家共享胜负导致 p 偏乐观。样本 < 5 直接判「不可用」。
- **隐藏分冻结**：连续 `min_len`（调用方传 2）局 `model_rank_elo` 完全相同。
- **匹配等待** = `MatchSuccess(本局 map_guid)` − 之前最近一次 `EventOnPlayerStartMatchStart`；取消次数 = 上次成功之后到本次成功之间的 `CancelMatch` 请求数。
- **合并去重**：`map_guid` 唯一；老日志没有则退化为 `cid + match_id + time`。

## 加功能 checklist

**解析一种新事件**
1. `model.rs`：给 `Match`/`Player` 加字段；
2. `logparse/scan.rs`：顶部建收集器 Vec → if/else-if 链里 push → 关联段用 `in_window`（或 `in_net`）写入 `Match`；
3. `report/card.rs`：在 `render_server_card` 的 `short`/`long` 列表或 `render_match` 的表格里显示；
4. `tests/`：用 `match_line()` 模板拼一段假日志，断言字段；
5. 更新本文件的「日志事件 → 字段」表和 CHANGELOG。

**加一张新表**
1. 若是新统计：写 `aggregate/<名字>.rs`（纯函数），在 `aggregate/mod.rs` 声明 `mod` + `pub use`；
2. 在 `report/insights.rs`（或更合适的子模块）写 `render_xxx()`：
   用 `build_table(headers, rows, aligns)` + `tint(t, color)`，不要自己拼边框；
3. 在 `report/mod.rs` 的 `Extra` 加字段（若需要由 main 计算），在 `render_full()` 里插入章节；
4. 在 `main.rs` 里计算并填进 `report::Extra`；
5. 补测试（`tests/aggregate.rs` 里已有 `make_match()` 模板）。

**加 CLI 参数**
- `main.rs` 的参数解析循环（`argv` 是 `Vec<String>`，用索引 `i` 遍历，`--merge` 会吃掉后续非选项参数）；
- 帮助文本在 `cli.rs::usage()`；
- 若涉及文件发现改 `cli.rs` / `discover.rs`。

## 常见坑

1. **`Width::wrap` 会截断 CJK**：tabled 折行按字节切，中文会出现 `�`。不要启用；宽表就自然超宽或重排内容。
2. **颜色必须渲染后上色**：`tint()` 按 `│` 切段、只给段内正文包 ANSI；往单元格里塞 ANSI 会让列宽算错。
3. **测试临时目录**：用 `target/test-tmp`（`env!("CARGO_MANIFEST_DIR")` 拼），不要用 `std::env::temp_dir()` —— 本机受限环境下会 `PermissionDenied`。
4. **跨文件/跨日**：凡涉及「时间窗口匹配」或「连接归属」，必须同时比较 `date`。
5. **`Cargo.toml` / `Cargo.lock` 与 vendor**：依赖走 `.cargo/config.toml` 的 source replacement；不要随意升级或改动 vendor；`cargo build --offline` 必须能过。
6. **测试里的 `match_line()` 没有结尾换行**：追加其它事件行前记得自己加 `\n`。
7. **`--scan` 上限**：默认 500 个日志 / 5 万条目；超限会记 `skipped` 并停止。
8. **`--me` 影响报表**：`apply_me` 之后才能调用 `render_full`；未标记「我」时个人定位/个人视角会留空。

## 测试与质量门禁

- `tests/parse.rs`：解析 + 选择（9 个）
- `tests/aggregate.rs`：群体统计 + 输出归属（15 个）
- `tests/sniff.rs`：内容嗅探（5 个）
- `tests/discover.rs`：目录扫描（7 个）
- 共 36 个；CI（`.github/workflows/ci.yml`）在 Ubuntu 上跑 `fmt --check` + `clippy -D warnings` + `test` + `build`，Windows/macOS 上 `test` + `build`。
- 本地改完至少跑：`cargo fmt --all && cargo test --offline && cargo clippy --all-targets --offline -- -D warnings`。

## 版本与发布

- SemVer；`Cargo.toml` 的 `version` 是唯一来源，tag 必须是 `vX.Y.Z` 且与之一致（CI `verify-version` 强校验）。
- 发版流程：`scripts/bump-version.ps1 -Version X.Y.Z` → 补 `CHANGELOG.md` → commit → tag → push tag → `.github/workflows/release.yml` 构建 5 平台产物并发布 Release（带 `SHA256SUMS.txt`、`Swatinem/rust-cache` 复用 `target/`）。
- **纯代码整理 / 重构不建议打 tag 发版**：直接 commit 到 `main` 即可，避免用户端产生「新版本」的无意义更新提示。
