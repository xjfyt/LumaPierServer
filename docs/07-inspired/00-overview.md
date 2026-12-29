# 外部项目借鉴总览

> **状态** — CURRENT · 选型结果与原始调研索引<br>
> **维护提示** — 按项目维护版本、借鉴方式、改造点、落地模块和复核记录。<br>
> **最后验证** — 2026-12-29（补充 OpenRemote 源码对照，历史验收按原日期）

## 一、来源台账

以下单项记录保留立项时的观察和后续改造。已采用 dockers-x Console 作为管理后台、同作者的 Server 作为信令与中继，原版 RustDesk 作为兼容会话引擎。CrossDesk 的状态墙、延时提示和运行统计采用独立实现。移动观看与桌面通道统计参考 OpenRemote，沿用本站协议。当前运行版本与验证结果见[架构](../01-overview/01-architecture.md)和[验收表](../08-progress/01-acceptance.md)。

| 项目 | 预期用途 |
|---|---|
| [RustDesk 客户端与开源服务端](projects/rustdesk.md) | 原版兼容、信令基线、上游更新与构建。 |
| [RustDesk Server Pro](projects/rustdesk-server-pro.md) | 功能清单 P01–P33、菜单与交互、兼容矩阵。 |
| [CrossDesk](projects/crossdesk.md) | 桌面设备视图、可选预览与协作。 |
| [TailRemote](projects/tailremote.md) | 浏览器原生解码、过期帧处理、输入合并与分项体积。 |
| [KuKu Remote](projects/kuku-remote.md) | 设备关注、连接路径与首帧确认。 |
| [OpenRemote](projects/open-remote.md) | 移动观看权限、桌面通道统计与设备卡片。 |
| [CrossDesk Server](projects/crossdesk-server.md) | 后台设备列表、状态墙、运营与维护。 |
| [dockers-x RustDesk Console](projects/dockers-x-console.md) | 主后端、控制台、数据迁移与管理 API。 |
| [dockers-x RustDesk Server](projects/dockers-x-server.md) | 配套信令、中继、部署与节点兼容。 |
| [RD Panel](projects/rdpanel.md) | 可替代母版，重点借鉴协议契约、授权、实时设备状态和 WebRTC。 |
| [databk RustDesk Console](projects/databk-console.md) | 节点调度、策略对照和自有构建服务。 |
| [rustdesk-web-core](projects/rustdesk-web-core.md) | 网页运行时基础候选。 |
| [temandroid RustDesk Web](projects/temandroid-web.md) | 网页远控优先试验。 |
| [rdweb](projects/rdweb.md) | 网页远控第二候选。 |
| [lejianwen RustDesk API](projects/lejianwen.md) | 迁移和旧接口参考。 |
| [kingmo888 RustDesk API Server](projects/kingmo888.md) | 旧版自托管及轻量 UI 对照。 |

## 二、使用边界

这里仅记录借鉴事实。排期见[实施计划](../09-archive/plans/2026-12-12-implementation.md)，技术取舍见[架构与选型](../09-archive/specs/2026-12-12-architecture-design.md)。正式落地后以实际代码和对应文档为准。

[返回文档中心](../README.md)
