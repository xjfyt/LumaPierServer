# RD Panel 借鉴记录

> **状态** — DRAFT · 仅调研，未移植<br>
> **维护提示** — 选用、升级或放弃此来源时复核基线并记录改造差异。<br>
> **最后验证** — 2026-12-12（静态核对）

## 一、来源与观察

[v0.27.0](https://github.com/bropines/rdpanel/releases/tag/v0.27.0) 与 [配套服务端分支快照](https://github.com/bropines/rustdesk-server/tree/23b46a639f7bc0389e5208ae528b2a7f750ff4b6)；后者不等于发布镜像提交。

参考[契约调研](https://github.com/bropines/rdpanel/blob/v0.27.0/docs/research/client-compat-1.4.6.md)、[在线状态和授权设计](https://github.com/bropines/rdpanel/blob/v0.27.0/docs/acl-policy.md)、WebRTC 和身份集成。用相同原版端作为 B 组对照。

## 二、落点和差异

拟用于可替代母版，重点借鉴协议契约、授权、实时设备状态和 WebRTC。

[管理 API](https://github.com/bropines/rdpanel/blob/v0.27.0/README.md#http-surface)单独命名。[客户端路由](https://github.com/bropines/rdpanel/blob/v0.27.0/internal/clientapi/clientapi.go#L174-L225)只直接匹配 7/65 管理脚本项。[策略](https://github.com/bropines/rdpanel/blob/v0.27.0/internal/store/strategies.go#L202-L232)缺用户层，[换向与录像](https://github.com/bropines/rdpanel/blob/v0.27.0/internal/clientapi/provisioning.go#L292-L337)未形成完整端到端行为。

## 三、变更记录

2026-12-12 首次登记。后续由[实施计划](../../09-archive/plans/2026-12-12-implementation.md)追踪选型，实际落地时补充模块、提交和测试证据。

[返回借鉴总览](../00-overview.md)
