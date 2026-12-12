# rustdesk-web-core 借鉴记录

> **状态** — DRAFT · 仅调研，未移植<br>
> **维护提示** — 选用、升级或放弃此来源时复核基线并记录改造差异。<br>
> **最后验证** — 2026-12-12（静态核对）

## 一、来源与观察

[f74fb05b](https://github.com/quietlydismantled/rustdesk-web-core/tree/f74fb05b1aa8c94613686a71bcab7e5ef8bc5e16) · 2026-12-12 默认分支快照。

提供对接 Flutter 网页桥的 TypeScript 会话实现，可保留 RustDesk 交互。

## 二、落点和差异

拟用于网页运行时基础候选。

上游清单对音频、终端、传输续传等列有缺口。选择前需固定代码提交并对齐本地协议。

## 三、变更记录

2026-12-12 首次登记。后续由[实施计划](../../09-archive/plans/2026-12-12-implementation.md)追踪选型，实际落地时补充模块、提交和测试证据。

[返回借鉴总览](../00-overview.md)
