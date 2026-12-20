# Changelog

本文件格式参考 [Keep a Changelog](https://keepachangelog.com/zh-CN/1.1.0/)，
版本号遵循 [语义化版本 2.0.0](https://semver.org/lang/zh-CN/)。

## [Unreleased]

### Performance

- 并行解析：
  - 多文件（`--merge` / `--scan` / `--history`）按文件并行：动态领取任务，最多 `min(CPU 核数, 文件数, 16)` 个线程，结果按原文件顺序汇总
  - 单文件 ≥512KB 时按行分块并行收集事件（`logparse::scan_text_parallel`），按块顺序合并，结果与单线程完全一致
  - 实测 8×3.44MB 日志：解析 174ms → 50ms（约 3.5×），报表除耗时数字外逐字节一致
- 新增 1 个并行/串行结果一致性测试（总计 37 个）

### Changed

- 重构：`report.rs` 拆为 `report/{mod,card,network,summary,insights}.rs`
- 重构：`aggregate.rs` 拆为 `aggregate/{mod,compare,freeze,trends,position,daily,encounters}.rs`
- 重构：`logparse.rs` 拆为 `logparse/{mod,scan,sniff}.rs`
- `main.rs` 中的帮助/错误/文件发现/读取移入 `src/cli.rs`
- 补充各模块文档与 `docs/ARCHITECTURE.md`（数据流、事件对照表、扩展 checklist）

## [0.7.0] - 2026-12-20

### Added

- **匹配阶段**：每局显示「匹配等待」秒数（最近一次开始匹配 → 匹配成功）与「本次匹配取消次数」；
  总体统计新增「平均匹配等待（最快/最慢）」
- **投降投票**显示最高票数（如「3 轮（最高 5 票）」）
- **打字发言**：统计局内文字发言的条数与总字数（`OnInputConfirmed input_length=N`，N=0 不计）
- 新增 1 个解析测试（总计 36 个）

### Changed

- 测试辅助函数拆出 `match_line()`，便于构造带额外事件的日志文本

## [0.6.0] - 2026-12-20

### Added

- **每日汇总**表（多天日志）：每天局数、胜负、胜率、真人/人机局数、隐藏分首末变化、平均卡顿、平均 RTT 峰值
- **玩家相遇**表：跨局反复出现的真人（队友/对手次数、所在阵营胜率、最近一次出现）
- 对局一览 / 战斗服务器一览 / 连接清单的时间列统一带上日期，多天合并后不会看串
- 战斗服一览的 RTT 峰值 ≥ 200ms 标 `⚠`
- 新增 4 个测试（总计 35 个）：每日汇总、玩家相遇、连接归属

### Fixed

- **多日日志合并后连接清单归属错乱**：连接与对局只按「当天秒数」匹配，不同天的同一时刻会串；
  现在 `Conn` 带日期，按 `(日期, 秒数)` 匹配，连接清单也按日期排序

## [0.5.0] - 2026-12-05

### Added

- **`-d/--scan <目录>`**：批量扫描目录内所有日志并合并显示，实验组对比与
  「我 vs 队均 / 敌均 / 全桌」都会在合并后的样本上计算
- 可重复给多个 `--scan`，结果按 `map_guid` 去重、按日期排序
- **`--depth <N>`**：控制递归层数（默认 2，范围 1–16）
- **扫描摘要**表：扫描目录数、检查文件数、命中日志数、跳过的非日志/异常项明细
- 跳过策略：目录不存在/无权限/读取失败/超限一律记录后继续，不中断
- 扫描上限保护：最多 500 个日志、5 万个目录条目
- 新增 `discover` 模块与 7 个测试（总计 31 个）

### Changed

- `--history` 成为 `--scan` 的别名，同样支持多目录与自定义深度
- 目录扫描跳过 `.github`、`AppData`、`Windows`、`Program Files` 等噪声目录
- 测试临时目录从系统 TEMP 改为 `target/test-tmp`，避免受限环境下 `PermissionDenied`

## [0.4.0] - 2026-12-05

### Added

- **内容嗅探**：自动发现与 `--history` 不再依赖 `.txt` 扩展名，
  `.log` / `.dat` / `.trace` / 无后缀文件均可识别（只读前 64KB）
- 嗅探判据：5 个强特征任一命中，或 6 个弱特征命中 ≥2 个
- 二进制识别：前 4KB 含 `NUL` 直接判为非日志
- 单文件 512MB 上限保护，避免误读大文件时吃满内存

### Changed

- 目录扫描跳过 `.git` / `target` / `vendor` / `node_modules` / `.github`
- 用 `-f` 显式指定的非日志文件：打一行提示后仍尝试解析，不直接拒绝
- 自动发现优先级：头部已含 `CombatGameStart` > 体积更大

## [0.3.0] - 2026-12-05

### Added

- 解析平安京客户端日志：对局划分、阵容、网络档案、局内交流统计
- 表格渲染（tabled 0.22）：服务器档案、10 人明细、车队明细、敌我对比、个人定位
- 群体统计：S 组 vs 非 S 组胜率（双比例 z 检验）、隐藏分冻结检测、历史趋势与迷你图
- `--merge` 多文件合并（按 `map_guid` 去重）、`--history` 目录扫描、`--me` 切换分析对象
- `--list-players` 列出候选玩家、`--brief` 只输出汇总
- 组队标记（`group_guid` ≥2 人）与实验组标记（S / L / H / P<n>）
- vendor 依赖入库，`cargo build` 可离线完成
- 19 个单元/集成测试

### Changed

- CLI 参数解析改为索引遍历，`--merge` 后可继续跟选项
- 代码拆分为 8 个模块（model / pyval / logparse / aggregate / selection / render / report / util）

### Fixed

- 回大厅的重连被误算进上一局（网络窗口收敛到「结束 +15s」）
- 探测 ping 污染建链统计（只统计本局战斗服与中继目标）

[Unreleased]: https://github.com/GukashaRe/paj-match-report/compare/v0.7.0...HEAD
[0.7.0]: https://github.com/GukashaRe/paj-match-report/releases/tag/v0.7.0
[0.6.0]: https://github.com/GukashaRe/paj-match-report/releases/tag/v0.6.0
[0.5.0]: https://github.com/GukashaRe/paj-match-report/releases/tag/v0.5.0
[0.4.0]: https://github.com/GukashaRe/paj-match-report/releases/tag/v0.4.0
[0.3.0]: https://github.com/GukashaRe/paj-match-report/releases/tag/v0.3.0
