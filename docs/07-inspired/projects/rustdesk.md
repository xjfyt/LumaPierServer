# RustDesk 客户端与开源服务端 借鉴记录

> **状态** — DRAFT · 仅调研，未移植<br>
> **维护提示** — 选用、升级或放弃此来源时复核基线并记录改造差异。<br>
> **最后验证** — 2026-12-12（静态核对）

## 一、来源与观察

[客户端 f8c0e7424](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/Cargo.toml#L1-L10) 、[1.5.5 发布](https://github.com/rustdesk/rustdesk/releases/tag/1.5.5) 与 [OSS Server 1.1.16](https://github.com/rustdesk/rustdesk-server/releases/tag/1.1.16)。

客户端是基础工程。Flutter、Rust、现有协议与多平台能力原样保留。OSS 服务端的信令、中继和注册行为作为基准。

## 二、落点和差异

拟用于原版兼容、信令基线、上游更新与构建。

[客户端协议子模块](https://github.com/rustdesk/hbb_common/blob/4aa4ed26519b15ede45ca3fa5b955c687b4cd3ae/protos/rendezvous.proto#L31-L83)已有控制权限与 WebRTC 字段，须检查实际信令是否传递。对照 [WebRTC 合并说明](https://github.com/rustdesk/rustdesk/pull/15684) 和[后续 OSS 信令](https://github.com/rustdesk/rustdesk-server/blob/691a45e851f68fd7144d5936990a7f7eab9278b4/src/rendezvous_server.rs#L859-L875)。

## 三、变更记录

2026-12-12 首次登记。[客户端仓](https://github.com/xjfyt/LumaPier)保留基线及原生会话实现。已在 Windows 验证官方签名包，Linux 合成桌面和 Edge 会话记录见[验收表](../../08-progress/01-acceptance.md)。

[返回借鉴总览](../00-overview.md)
