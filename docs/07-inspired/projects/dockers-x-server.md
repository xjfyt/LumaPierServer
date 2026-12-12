# dockers-x RustDesk Server 借鉴记录

> **状态** — DRAFT · 仅调研，未移植<br>
> **维护提示** — 选用、升级或放弃此来源时复核基线并记录改造差异。<br>
> **最后验证** — 2026-12-12（静态核对）

## 一、来源与观察

[v0.2.68](https://github.com/dockers-x/rustdesk-server/releases/tag/v0.2.68)，[打包文件](https://github.com/dockers-x/rustdesk-server/blob/v0.2.68/docker/Dockerfile#L1)关联 Console v0.2.66。

既有 RustDesk 通信服务分支，包含[向控制台判定连接权限的调用](https://github.com/dockers-x/rustdesk-server/blob/v0.2.68/src/rendezvous_server.rs#L1335-L1360)和中继请求集成。

## 二、落点和差异

拟用于配套信令、中继、部署与节点兼容。

[能力说明](https://github.com/dockers-x/rustdesk-server/blob/v0.2.68/docs/client-capabilities.md#not-implemented-here)列出 WebRTC 等限制，其中部分 ACL 描述与同版代码存在差异。以固定构建的实际行为定结论。

## 三、变更记录

2026-12-12 首次登记。已采用 0.2.68 的 Linux amd64 归档，校验固定摘要。直连、强制中继、浏览器中继、登录回查和撤权已测。当前信令只接受键鼠、剪贴板、文件三项禁用位。

[返回借鉴总览](../00-overview.md)
