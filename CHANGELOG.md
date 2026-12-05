# Changelog

本文件格式参考 [Keep a Changelog](https://keepachangelog.com/zh-CN/1.1.0/)，
版本号遵循 [语义化版本 2.0.0](https://semver.org/lang/zh-CN/)。

## [Unreleased]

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

[Unreleased]: https://github.com/GukashaRe/paj-match-report/compare/v0.3.0...HEAD
[0.3.0]: https://github.com/GukashaRe/paj-match-report/releases/tag/v0.3.0
