# paj-match-report

《决战！平安京》客户端日志 · **每局「敌我数据 + 网络档案 + 匹配画像」** 与 **跨文件群体统计**（Rust）。

> ## ⚠️ 免责声明（请先读）
>
> **本工具仅供赛后辅助复盘与个人数据分析使用。**
>
> - 它**只读取**你本地已生成的客户端日志，**不修改**游戏客户端、内存、网络数据包，不注入任何进程；
> - 它**不提供任何**自动操作、自动瞄准、透视、加速、脚本挂机等破坏游戏公平性的功能，也不应被用于此类目的；
> - 输出的「实验分组」「隐藏分」等字段只是**对日志原文的还原与统计**，不代表官方机制，结论仅供个人参考；
> - 请勿将本工具用于商业用途，或上传、公开他人的账号标识（guid）、昵称等个人信息；
> - 本项目与游戏开发商、发行商**无任何关联**，未获其授权或背书；
> - 使用者应自行遵守游戏用户协议与当地法律法规，因使用本工具产生的一切后果由使用者自行承担。
>
> 若你不认同以上任一条，请勿使用本项目。

- 表格用 **[tabled](https://crates.io/crates/tabled) 0.22**（圆角边框、自动列宽、CJK 宽度正确）
- 颜色在渲染后按行上色，不参与列宽计算，永不错位
- 依赖已 vendor 入仓，`cargo build` **无需联网**

## 快速开始

```powershell
cd paj-match-report
cargo build --release

# 单文件
.\target\release\paj-match-report.exe --file "..\2026年12月5日00点19分.txt"

# 多文件合并（群体分析）
.\target\release\paj-match-report.exe --merge a.txt b.txt c.txt --brief

# 批量扫描目录（扫不动的自动跳过），合并显示
.\target\release\paj-match-report.exe --scan "D:\paj_log" --depth 3

# 多个目录一起扫
.\target\release\paj-match-report.exe --scan "D:\paj_log\2026-11" --scan "D:\paj_log\2026-12"

# 换个人分析
.\target\release\paj-match-report.exe --list-players
.\target\release\paj-match-report.exe --me "未觉扒鸡开心过"
```

## 命令行

| 参数 | 说明 |
|---|---|
| `[日志文件...]` | 位置参数，可给多个（等价 `--merge`）；**文件名/扩展名任意** |
| `-f, --file <路径>` | 指定单个日志，可重复；不看扩展名 |
| `--merge <f1> <f2> …` | 合并多个日志；会自动按 `map_guid` 去重、按日期排序 |
| `-d, --scan <目录>` | **批量扫描目录内所有日志并合并显示**（可重复给多个目录） |
| `-H, --history <目录>` | 同上（别名，语义偏「历史趋势」） |
| `--depth <N>` | 目录扫描递归层数，默认 2，范围 1–16 |
| `--me <昵称\|guid>` | 指定「我」；默认用日志里的本机玩家 |
| `-l, --list-players` | 只列出出现过的玩家（guid / 昵称 / 出场局数） |
| `-b, --brief` | 只输出汇总，不逐局打印 |
| `--no-color` | 关闭 ANSI 颜色（`NO_COLOR` 同样生效） |

`--me` 匹配优先级：**guid 精确 → 昵称精确 → 昵称包含（必须唯一）**，失败列候选并返回退出码 2。

## 每局输出

1. **服务器档案**：战斗服 `IP:端口`、cid、subid、地图、阵营、加载耗时、英雄/Ban、KCP 卡顿、RTT、加载 FPS、热状态、信号、双人车、实际建链（含切换序列）、重连、断连、中继节点；
   以及 **匹配等待（含取消次数）**、**投降投票最高票数**、**打字发言（条数/字数）**
2. **10 人明细**：`# / 阵营 / 玩家 / 类型 / 组队 / 实验 / 段位 / 段位分 / 匹配分 / 隐藏分 / 修正分`
   - `组队`：`group_guid` 相同且 ≥2 人 → 双排/车队，标 `A`/`B`
   - `实验`：`S`=is_supai / `L`=连败补偿(3lose=0.45) / `H`=回流 / `P<n>`=proto 组
3. **车队明细**（有车队才出现）：编号 / 阵营 / 人数 / 成员
4. **敌我对比** + **个人定位**：

```
▶ 个人定位（我 vs 队伍 / 敌方 / 全桌）
╭───────────┬────────┬────────┬────────╮
│ 维度      │ 隐藏分 │ 匹配分 │ 段位分 │
├───────────┼────────┼────────┼────────┤
│ 我        │   1156 │    956 │    965 │
│ 我方均    │ 1219.8 │  951.2 │ 1078.2 │
│ 敌方均    │   1307 │ 1078.4 │ 1169.2 │
│ 全桌均    │ 1263.4 │ 1014.8 │ 1123.7 │
│ 敌方最弱  │   1147 │    963 │    965 │
│ 我−队均   │  -63.8 │   +4.8 │ -113.2 │
│ 我−敌均   │   -151 │ -122.4 │ -204.2 │
│ 我−全桌   │ -107.4 │  -58.8 │ -158.7 │
╰───────────┴────────┴────────┴────────╯
```

## 群体 / 趋势输出（多文件时）

| 表 | 内容 |
|---|---|
| **每日汇总** | 多天日志时按日期给出：局数/胜负/胜率/真人·人机局数/隐藏分首末变化/平均卡顿/平均 RTT 峰值 |
| **玩家相遇** | 跨局反复出现的真人：出场局数、当队友/当对手各几次、所在阵营胜率、最近出现日期（默认 Top 10） |
| **S 组 vs 非 S 组** | 真人局的玩家·局胜率、差值、双比例 z 检验（p 值）；样本不足会明确提示 |
| **隐藏分冻结** | 连续不变的隐藏分区间：起止时间、连续局数、期间段位变化、期间战绩 |
| **历史趋势** | 按天（或每 8 局）分桶：隐藏分、真人局胜率、人机占比、总胜率 + ▁▂▃▄▅▆▇█ 迷你图 |
| 分组统计 | 真人局 / 人机局 / 合计 各自的局数、战绩、胜率、平均分差、平均卡顿 |
| 实验分组分布 | S/L/H/P1-P3/F1 的人次、敌我分布、命中我的局数 |
| 战斗服务器一览 | 每局时刻（带日期）、cid、战斗服 IP:端口、subid、实际建链、卡顿、RTT 峰值（≥200ms 标 `⚠`） |
| 全部网络连接清单 | 时刻、你 → 目标、类型、归属 |
| 全部对局一览 | 开始（带日期）、双方均值与 Δ、敌方最弱（`✓` = 我不弱于它）、卡顿 |
| 总体统计 | 胜率、真人/人机拆分、卡顿合计、最差网络局、建链次数 |

## 日志识别（不依赖扩展名）

自动发现与目录扫描都**只读文件头做内容嗅探**，所以 `.txt`、`.log`、`.dat`、`.trace`、甚至没有后缀的文件都能识别：

| 判据 | 内容 |
|---|---|
| 强特征（任一命中即是日志） | `CombatGameStart`、`SwitchToLoaderContextTask`、`[CLIENT] Change Work Dir`、`asiocore`、`Netease/moba` |
| 弱特征（需 ≥2 个） | `[SCRIPT]`、`[DEVICE]`、`player_combat_logic`、`[BigLittleUtils]`、`com.netease.moba`、`device model is` |

规则细节：

- 只读每个文件的**前 64KB**，不做全量扫描；
- 前 4KB 含 `NUL` 字节的二进制文件直接判为非日志；
- 当前目录自动发现时，优先选**头部已出现 `CombatGameStart`** 的文件，其次比体积；
- 目录扫描会跳过 `.git` / `target` / `vendor` / `node_modules` / `.github`；
- 显式用 `-f` 指定的文件即使嗅探不通过也**仍会尝试解析**（只打一行提示），避免日志格式变动时被一刀切拒绝；
- 单个文件超过 512MB 直接拒绝，防止把内存吃满。

```powershell
# 下列三种都能正常工作
paj-match-report                      # 目录里全是 .dat / 无后缀文件
paj-match-report game_log_noext       # 无后缀
paj-match-report --history .          # 只认内容，notes.txt 会被跳过
```

## 批量扫描目录

```powershell
paj-match-report --scan D:\paj_log            # 默认递归 2 层
paj-match-report --scan D:\a --scan D:\b --depth 4
paj-match-report -d . --brief                  # 只看汇总
```

行为：

- 对每个目录递归遍历，**只按内容判断是不是日志**（`.txt` / `.dat` / `.log` / 无后缀都行）；
- 自动跳过 `.git` / `.github` / `target` / `vendor` / `node_modules` / `AppData` / `Windows` / `Program Files` 以及所有点开头目录；
- **扫不动就跳过，不中断**：
  | 情况 | 处理 |
  |---|---|
  | 目录不存在 / 无权限 | 记一条「异常跳过项」，继续扫下一个 |
  | 子目录读取失败 | 同上 |
  | 文件读取失败 | 同上 |
  | 内容不像日志 | 只计数，不逐个刷屏 |
  | 超过 500 个日志 / 5 万个条目 | 停止并记录上限原因 |
- 命中多个目录里的同一个文件会**自动去重**（按 canonicalize 路径）；
- 扫描完在报表顶部输出「扫描摘要」表 + stderr 一行简讯：

```
▍扫描摘要
╭──────────────┬──────╮
│ 扫描目录     │ 1 个 │
│ 递归层数     │ 3 层 │
│ 检查文件     │ 4 个 │
│ 命中日志     │ 3 个 │
│ 跳过：非日志 │ 1 个 │
│ 跳过：异常   │ 0 个 │
╰──────────────┴──────╯
```

- 一个日志都没扫到时，报错并说明跳过了多少，退出码 1。

## 关键口径

- **网络窗口 = 结束 +15s**：`stuck_data`/`close_connection` 在结束后约 10s 上报，回大厅重连（95s 后）不会算进上一局。
- **合并去重**：按 `map_guid` 唯一；老日志没有该字段时退化为 `cid + match_id + time`。
- **跨日匹配**：多文件合并后，连接归属与事件窗口都按「日期 + 秒数」判断，不同天的同一时刻不会串。
- **匹配等待** = 匹配成功(MatchSuccess, 按本局 map_guid 匹配) − 之前最近一次「开始匹配」；取消次数 = 上次匹配成功之后到本次成功之间的 `CancelMatch` 请求数。
- **打字发言**只统计 `OnInputConfirmed` 且 `input_length > 0`；信号与快捷语单独计数，不算在内。
- **人机不进均值**；分数 0 显示 `—`。
- **S 对比只统计真人局**，观测单元是「玩家·局」；同局玩家共享胜负，p 值偏乐观（表里已注明）。
- **段位不比强弱**（数字越小段位越高），只比匹配分/隐藏分/段位分。
- **Δ = 我 − 参照**；`✓` = 我不弱于敌方最弱。

## 代码结构

```
src/
├── main.rs              CLI 流程 + 解析编排（多文件并行 parse_all_files、单文件内部并行）
├── cli.rs               帮助文本、错误退出、默认日志发现、读文件
├── lib.rs               库入口 + 数据流/模块地图（新接手先看这里）
├── model.rs             Player / Match / Conn / NetStat / FpsStat
├── pyval.rs             Python 字面量解析器
├── util.rs              格式化 / 均值 / 日志字段提取
├── discover.rs          目录批量扫描（内容嗅探 + 跳过策略 + 去重）
├── selection.rs         「我」的解析与切换
├── render.rs            tabled 表格构建 / CJK 宽度 / 渲染后上色
├── logparse/
│   ├── mod.rs           ScanResult + scan_log（门面）
│   ├── scan.rs          逐行扫描、事件识别、按时间窗口关联到局（含分块并行 scan_text_parallel）
│   └── sniff.rs         内容嗅探（不看扩展名）
├── aggregate/
│   ├── mod.rs           合并去重 merge_matches / me_in
│   ├── compare.rs       S 组 vs 非 S 组 + 双比例 z 检验
│   ├── freeze.rs        隐藏分冻结检测
│   ├── trends.rs        趋势分桶 + sparkline
│   ├── position.rs      个人定位（我 vs 队/敌/全桌）
│   ├── daily.rs         每日汇总
│   └── encounters.rs    玩家相遇
└── report/
    ├── mod.rs           Meta / Extra / render_full（门面）
    ├── card.rs          每局：档案卡 / 10 人明细 / 车队 / 个人定位
    ├── network.rs       战斗服务器一览 / 连接清单
    ├── summary.rs       对局总览 / 总体统计 / 分组统计 / 实验分布 / 玩家列表
    └── insights.rs      S 组对比 / 冻结 / 趋势 / 每日 / 相遇 / 扫描摘要

tests/
├── parse.rs       9 个解析与选择测试
├── aggregate.rs   15 个群体统计测试
├── sniff.rs       5 个内容嗅探测试
└── discover.rs    7 个目录扫描测试

docs/
└── ARCHITECTURE.md     数据流、模块地图、日志事件对照表、扩展 checklist、常见坑

.github/workflows/
├── ci.yml         三平台 fmt / clippy / test / build
└── release.yml    打 tag 后自动构建 5 个平台产物并发布 Release

scripts/
└── bump-version.ps1  按 SemVer 升级版本号
```

`cargo test` 共 **37 个测试**，`cargo build --release --offline` 无警告。
解析是多线程的：多文件按文件并行（`--merge` / `--scan` 时每个文件一个任务），单文件 ≥512KB 时按行分块并行；合并顺序固定，输出与串行版本一致。
`.gitignore` 只忽略 `target/`（`vendor/` 必须提交才能离线构建）。
想改代码/加功能前，先读 [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md)。

## 健壮性

| 场景 | 行为 |
|---|---|
| 文件不存在 / 空文件 | 报错或跳过并记入「解析告警」，退出码 1 |
| 日志没有对局记录 | 明确提示，退出码 1 |
| 某局 `combat_info` 解析失败 | 跳过该局，其余照常 |
| 多文件重复对局 | 按 `map_guid` 去重，不会重复计数 |
| 文件名/扩展名任意 | 自动发现与 `--history` 只按内容嗅探（前 64KB），`.dat`/无后缀均可 |
| 误把非日志交给 `-f` | 打一行提示后仍尝试解析，不会直接拒绝 |
| 超大文件（>512MB） | 跳过并记入「解析告警」，不会 OOM |
| `--scan` 目录不可读 / 不存在 | 记「异常跳过项」后继续扫其他目录，不中断 |
| `--scan` 命中过多 | 500 个日志 / 5 万条目上限，触顶时记录原因并停止 |
| 多个目录重复命中同一文件 | 按 canonicalize 路径去重 |
| `--merge` 后跟选项 | 正确回退，不会吞掉 `--brief` 之类的参数 |
| `--me` 找不到 / 有歧义 | 列候选，退出码 2 |
| `--me` 只出现在部分局 | stderr 提示「N/M 局」，个人视角自动留空 |
| 样本过小 / 单桶趋势 | 明确写「样本不可用」「需要至少 2 天日志」 |

## 本仓库日志的实测结论

| 局 | 战斗服 | 结果 | 双人车 | 我 vs 队均（隐藏分） | 敌方最弱 | 卡顿 |
|---|---|---|---|---|---|---|
| 1 | 42.186.89.222:19138 | 胜 | 我方 1 组（A：赤琴枝 + W菜，别D我） | 1156 vs 1171（-15） | AI 局 | 21 次/103s |
| 2 | 42.186.103.16:23230 | 负 | **敌方 2 组**（A、B） | 1156 vs 1209（-53） | 1317 | 8 次/38s |
| 3 | 42.186.94.98:18163 | 胜 | 无 | 1156 vs 1302（-146） | AI 局 | 12 次/71s |
| 4 | 42.186.102.15:21442 | 胜 | 无 | 1156 vs 1220（-64） | **1147 ✓** | 33 次/182s |

- **隐藏分冻结**：1156 连续 **4 局**未变（20:21:38 → 21:13:50），期间段位 21 → 22、战绩 3/4 —— 段位在涨、隐藏分零方差。
- 分组：真人局 1 胜 1 负（50%）、人机局 2 胜 0 负（100%）、合计 75%。
- 第 4 局：我 1156 < 队均 1220 < 敌均 1307 <→ 全桌 1263，敌方最弱 1147（略低于我）。
- 我方 4 局全部落在 `S` + `P3`；`L`（连败补偿组）我一次没进，队友里 7 人次。

## 版本管理与发布

### 版本号规范

遵循 **[语义化版本 2.0.0](https://semver.org/lang/zh-CN/)**：`MAJOR.MINOR.PATCH[-pre][+build]`

- **MAJOR**：不兼容的 CLI / API 变更（如参数改名、输出结构大改）
- **MINOR**：向后兼容的新功能（新表、新参数）
- **PATCH**：向后兼容的修复（解析 bug、措辞修正）

### 唯一来源

版本号只写在 **`Cargo.toml` 的 `[package] version`**，
CI 会强校验 **git tag 与之一致**，不一致直接失败（防止「tag 打了但忘了改版本」）：

```
tag v0.4.0  ←→  Cargo.toml version = "0.4.0"
```

`paj-match-report --version` 打印的就是这个值。

### 发布流程

```powershell
# 1) 升版本号（同时会在 CHANGELOG.md 顶部插入新小节）
powershell -ExecutionPolicy Bypass -File scripts/bump-version.ps1 -Version 0.4.0

# 2) 补完 CHANGELOG，检查改动
git diff

# 3) 提交 + 打 tag + 推送（--follow-tags 会把 tag 一起推）
git add -A
git commit -m "chore(release): v0.4.0"
git tag -a v0.4.0 -m "v0.4.0"
git push origin main --follow-tags
```

推送 tag 后 `.github/workflows/release.yml` 自动执行：

1. `verify-version`：校验 tag 与 `Cargo.toml` 一致
2. `build`：矩阵编译 5 个目标
3. `release`：汇总产物 + `SHA256SUMS.txt`，用 GitHub 自动生成的 release notes 发布

### 构建产物

| 目标三元组 | 运行平台 | 包格式 |
|---|---|---|
| `x86_64-unknown-linux-gnu` | Linux x64（glibc） | `.tar.gz` |
| `x86_64-unknown-linux-musl` | Linux x64（静态链接，任意发行版） | `.tar.gz` |
| `x86_64-pc-windows-msvc` | Windows x64 | `.zip` |
| `x86_64-apple-darwin` | macOS Intel | `.tar.gz` |
| `aarch64-apple-darwin` | macOS Apple Silicon | `.tar.gz` |

每个包内含二进制 + `README.md` + `LICENSE`；Release 附 `SHA256SUMS.txt` 校验和。

### 编译缓存

两个工作流都用 [`Swatinem/rust-cache`](https://github.com/Swatinem/rust-cache) 缓存 `~/.cargo` 与 `target/`：

| 工作流 | 缓存 key | 效果 |
|---|---|---|
| CI | `ci-<os>` | 同 OS 的下次运行复用增量产物 |
| Release | `release-<target>` | 同一 target 的下次发布会跳过绝大部分重编译 |

配置了 `cache-on-failure: true`，构建失败也能留下缓存供下次复用。
由于依赖已 vendor 进仓库，`registry` 缓存意义不大，收益主要来自 `target/` 的增量编译。

### 手动触发

- 打 tag：自动构建 + 发布
- Actions 页面手动 `Run workflow`（`workflow_dispatch`）：**只构建**，不发布 Release，用于验证某个分支能否编过

## 依赖与离线构建

`vendor/` 放置 6 个 crate（tabled、papergrid、bytecount、fnv、unicode-width、testing_table），
配合 `.cargo/config.toml` 的 source replacement，`cargo build` 不需要网络。

> 本机 `cargo` 访问 crates.io 时 schannel 报 `SEC_E_NO_CREDENTIALS`，`comfy-table` 拉不下来，
> 因此改用本地 registry 缓存里的 `tabled` 并 vendor 入仓。

## 已知限制

- 只解析 `CombatGameStart` 的阵容快照，日志无逐秒经济/装备/伤害。
- 英雄只有 id，没有中文名。
- `group_guid` 只能识别「同局同组」，跨局车队无法关联。
- 日期靠日志里的 Python 时间戳（`YYYY-MM-DD`）判定；老日志没有该行时会退化为空日期。
- Windows 旧控制台可能需要 `chcp 65001`。

## 免责声明（完整版）

1. **用途限定**：本工具仅供**赛后复盘、自我数据统计与学习 Rust/日志分析**使用。它假设你在自己设备上、对自己的日志做分析。
2. **不干预游戏**：项目全程只做「读取本地日志文本 → 解析 → 打印表格」，不含任何注入、Hook、改包、模拟输入、自动化操作能力。
3. **数据来源**：所有字段均来自客户端自行写下的日志；「隐藏分 / 匹配分 / 实验分组」等名称是**日志字段名的直译**，不是官方术语，也不代表官方承认的机制。
4. **隐私**：日志含账号标识（guid）、昵称、IP 等。分享报表前请自行脱敏；请勿公开他人信息。
5. **无担保**：软件按 MIT 协议「AS IS」提供，不对统计结论的正确性、完整性作任何担保；由结论推导出的判断（如「被系统针对」）属个人观点。
6. **合规**：请自行确认你的使用方式符合游戏用户协议与当地法律；因违反协议或法律产生的后果与作者无关。
7. **非官方**：本项目与网易、决战！平安京官方无任何关联。

## 许可证

[MIT](LICENSE) © 2026 GukashaRe
