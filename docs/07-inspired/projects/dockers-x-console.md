# dockers-x RustDesk Console 借鉴记录

> **状态** — DRAFT · 仅调研，未移植<br>
> **维护提示** — 选用、升级或放弃此来源时复核基线并记录改造差异。<br>
> **最后验证** — 2026-12-12（静态核对）

## 一、来源与观察

[v0.2.66](https://github.com/dockers-x/rustdesk-console/releases/tag/v0.2.66) · Rust、Axum、SeaORM、React、Vite。

优先评估作为管理服务母版。具备[客户端和脚本路由](https://github.com/dockers-x/rustdesk-console/blob/v0.2.66/crates/server/src/http/router.rs#L35-L197)、[角色授权接口](https://github.com/dockers-x/rustdesk-console/blob/v0.2.66/crates/server/src/http/security.rs#L74-L92)、[策略分配](https://github.com/dockers-x/rustdesk-console/blob/v0.2.66/crates/server/src/services/strategy.rs#L406-L453)及地址簿等实现。

## 二、落点和差异

拟用于主后端、控制台、数据迁移与管理 API。

9 个脚本中 50/65 在主路由文件直接匹配，15 个缺口集中于角色。停用策略会继续查找，脚本的控制台审计返回空页。需分项整改与回归。

## 三、变更记录

2026-12-12 首次登记。已用该项目作服务端基线。第 2 节的角色、策略和审计缺口已单独处理，见[变更范围](../../08-progress/02-changes.md)。九个原版脚本的 65 项请求在 PostgreSQL 上实调通过。

[返回借鉴总览](../00-overview.md)
