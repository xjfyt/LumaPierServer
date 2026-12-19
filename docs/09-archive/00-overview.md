# 方案与实施归档

> **状态** — ARCHIVED · 立项时的调研与实施计划<br>
> **维护提示** — 选型、版本、排期或验收目标变化时追加有日期的快照并更新本页。<br>
> **最后验证** — 2026-12-19（本轮相关改动，历史验收按原日期）

## 一、阅读顺序

本目录保留开发前的判断、估算和当时的空仓状态。实施后选用 PostgreSQL 管理业务数据，并将 [Windows 客户端](https://github.com/xjfyt/lumapier) 与服务端分别维护。请以[当前功能验收表](../08-progress/01-acceptance.md)和[部署说明](../02-getting-started/01-deploy.md)为准。

| 顺序 | 文件 | 用途 |
|---|---|---|
| 1 | [实施计划](plans/2026-12-12-implementation.md) | 工作量、里程碑、首轮选型和任务 |
| 2 | [Pro 功能与界面验收表](specs/2026-12-12-pro-parity-design.md) | 按角色、页面、平台和实际效果界定完成 |
| 3 | [架构与选型](specs/2026-12-12-architecture-design.md) | 候选后端取舍、权责边界、CrossDesk 改动范围 |
| 4 | [接口核对清单](specs/2026-12-12-api-compatibility-design.md) | 原版客户端与 9 个管理工具的独立契约 |
| 5 | [联调和发布验收](specs/2026-12-12-validation-design.md) | 测试拓扑、数据样例、通过标准、升级与恢复 |
| 6 | [第二轮检查和发布顺序](plans/2026-12-13-beta9.md) | 按使用场景排查、分工、平台验证、发布检查与回退边界 |
| 7 | [连接质量与运维实施计划](plans/2026-12-19-session-quality.md) | 两端实施顺序、回归与回退范围 |
| 8 | [管理台巡检与界面实施计划](plans/2026-12-19-operations-console.md) | 总览、设备视图与导航效率 |

## 二、后续维护

采用 [文档规则](../00-doc-rules.md)。实现后把行为与验证方法写入相应编号模块，保留日期快照。候选来源和复核位置见[借鉴总览](../07-inspired/00-overview.md)。[返回文档中心](../README.md)。
