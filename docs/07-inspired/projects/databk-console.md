# databk RustDesk Console 借鉴记录

> **状态** — DRAFT · 仅调研，未移植<br>
> **维护提示** — 选用、升级或放弃此来源时复核基线并记录改造差异。<br>
> **最后验证** — 2026-12-12（静态核对）

## 一、来源与观察

[Console 1.14.0](https://github.com/databk/rustdesk-console/releases/tag/1.14.0)、[Server 1.2.0](https://github.com/databk/rustdesk-server/releases/tag/1.2.0)。

参考[三层策略查找](https://github.com/databk/rustdesk-console/blob/1.14.0/src/modules/strategy/strategy.service.ts#L783-L823)、[节点管理](https://github.com/databk/rustdesk-console/blob/1.14.0/docs/server-management.md)和[构建工作流调度](https://github.com/databk/rustdesk-console/blob/1.14.0/src/modules/custom-client/custom-client.service.ts#L93-L187)。

## 二、落点和差异

拟用于节点调度、策略对照和自有构建服务。

[Web 端集成](https://github.com/databk/rustdesk-console/blob/1.14.0/docs/web-client-integration.zh-CN.md)与原生连接的权限边界分别验收。内网构建任务不能要求公共执行器直接访问内网。

## 三、变更记录

2026-12-12 首次登记。后续由[实施计划](../../09-archive/plans/2026-12-12-implementation.md)追踪选型，实际落地时补充模块、提交和测试证据。

[返回借鉴总览](../00-overview.md)
