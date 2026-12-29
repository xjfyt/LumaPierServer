# LumaPierServer 文档中心

> **状态** — CURRENT · v0.1.4 服务端与历史记录<br>
> **对应代码** — `crates/`、`web/`、`deploy/`、`tools/`<br>
> **维护提示** — 增删模块、改变默认部署和更新验收结论时同步调整索引。<br>
> **最后验证** — 2026-12-29（核对移动会话、部署路径和版本说明）

**v0.1.4 新增**　手机目录显示同账号 Windows 电脑支持的模式与占用状态。Android 接听可在确认邀请后单独计时等待系统授权。设备直连后仍由站点维护会话和撤销。管理台单列新版桌面实时统计，旧设备心跳和审计沿用原有口径。参阅[接口和兼容约定](10-developer-api/01-contract.md)、[管理台说明](04-modules/01-console.md)与[隔离验证记录](08-progress/05-current.md)。

[v0.1.4 发行页](https://github.com/xjfyt/LumaPierServer/releases/tag/v0.1.4) 提供服务端离线包。v0.1.3 与 v0.1.4 均使用管理库 298。升级前先阅读[本版说明](08-progress/09-release-014.md)和[管理库 296、297 升级演练](08-progress/05-current.md)。

先读[安装与首次连接](02-getting-started/01-deploy.md)。运维从[备份恢复](05-maintenance/01-recovery.md)开始，评估能否替代现有系统请读[逐项验收](08-progress/01-acceptance.md)。

## 一、按任务查找

| 目录 | 当前内容 |
| --- | --- |
| 00 约定 | [文档和开发规则](00-doc-rules.md) |
| 01 概览 | [架构、组件和版本](01-overview/01-architecture.md) |
| 02 快速开始 | [安装、桌面登记与首次连接](02-getting-started/01-deploy.md) · [双架构离线部署和校验](02-getting-started/02-offline.md) |
| 03 配置 | [端口、网络与配置优先级](03-config/01-network.md) · [同机 Nginx 接入 HTTPS 和 WSS](03-config/02-proxy.md) · [客户端网页授权与企业单点登录](03-config/03-sign-in.md) |
| 04 功能模块 | [用户、权限、设备、策略和审计](04-modules/01-console.md) · [个人设备偏好与旧数据迁移](04-modules/02-device-preferences.md) |
| 05 维护 | [日常巡检与容量管理](05-maintenance/02-operations.md) · [升级、备份、恢复和排障](05-maintenance/01-recovery.md) |
| 06 构建 | [源码构建、Windows 预置包与版本发布](06-build/01-build.md) |
| 07 借鉴 | [项目来源与选型记录](07-inspired/00-overview.md) |
| 08 进度 | [v0.1.4 下载、升级与已知问题](08-progress/09-release-014.md) · [v0.1.3 历史说明](08-progress/08-release-013.md) · [主分支回归范围](08-progress/05-current.md) · [beta.11 历史说明](08-progress/07-beta11.md) · [beta.10 历史说明](08-progress/06-beta10.md) · [beta.9 历史说明](08-progress/04-beta9.md) · [功能验收和限制](08-progress/01-acceptance.md) · [前期回归清单](08-progress/03-regression.md) · [首轮变更](08-progress/02-changes.md) |
| 09 历史归档 | [实施计划、接口清单、版本对照和验证设计](09-archive/00-overview.md) |
| 10 接口 | [桌面目录与实时协助、客户端、官方脚本和后台 API](10-developer-api/01-contract.md) |
| 11 运行平台 | [各平台验证状态](11-hosts/01-support.md) |

## 二、对照资料

[Windows 工具与客户端源码](https://github.com/xjfyt/LumaPier)由客户端仓维护。以下中文专题沿用上游文件名，按 LumaPier 现行实现补充适用条件。安装、升级和恢复请先读上表中的 02 和 05 章。

| 需要核对的内容 | 中文专题 |
| --- | --- |
| 开发者密钥、权限、分页和 SDK 示例 | [开发者接入](developer-access.zh-CN.md) |
| 设备上下线、通知渠道、模板与投递结果 | [通知路由](notification-routing.zh-CN.md) |
| 预配置包、自建客户端签名与下载门户的区别 | [自有签名客户端](self-signed-client.zh-CN.md) |
| 数据库状态、独立 SQLite 快照和远程备份 | [本地运维命令](local-maintenance.zh-CN.md) |
| 现行连接授权、原版客户端上报和上游升级记录 | [安全升级与客户端兼容性](security-upgrade.zh-CN.md) |

## 三、如何查阅历史资料

- [立项快照](09-archive/00-overview.md)中的候选版本、静态接口差距和空仓状态仅反映调研当天的情况。当前能力和限制见[逐项验收](08-progress/01-acceptance.md)。
- `docs/releases/` 记录上游版本，`docs/superpowers/` 保存原项目的设计和开发计划。两者沿用原文与原目录。LumaPier 的本轮变化和升级步骤见[v0.1.4 正式版说明](08-progress/09-release-014.md)，实际可下载的版本以[发布页](https://github.com/xjfyt/LumaPierServer/releases)为准。
- 旧审查记录和英文契约用于追溯。对接当前版本先读[接口调用约定](10-developer-api/01-contract.md)，再核对对应的实现和公开验收记录。

[界面图和采集说明](assets/README.md)均使用合成数据，图中地址、名称和统计量仅用于解释交互。
