# LumaPierServer 服务端 v0.1.3

> **状态** — CURRENT · 正式版说明，下载附件以 [GitHub 发行页](https://github.com/xjfyt/LumaPierServer/releases/tag/v0.1.3) 为准<br>
> **对应代码** — [镜像与工作区构建提交](https://github.com/xjfyt/LumaPierServer/commit/bcdb4c0982ceb0b87c42392ec568aa859397a2a5) `bcdb4c0982ce`<br>
> **维护提示** — 升级前请在隔离环境演练管理库迁移、恢复、授权与桌面连接。<br>
> **最后验证** — 2026-12-26（构建、恢复和协议验证范围见第四节）

## 一、升级前必读

**请先结束会话并备份，升级服务端后再升级两端桌面程序。** beta.11 缺少新版桌面登记和实时通道，不能直接配合新桌面版建立会话。本版管理库为 298，沿用 PostgreSQL 17。由 beta.11 升级时会依次经过 297 与 298。新增个人设备偏好、桌面设备登记及登录索引。旧设备和登录记录不会自动变成可连接的桌面实例。请先在隔离副本上比较用户、设备归属、偏好和登录记录，并为大表建索引预留时间与空间。

1. 保存旧镜像、配置和信令身份，在原部署目录按[备份、恢复与回退指南](https://github.com/xjfyt/LumaPierServer/blob/bcdb4c0982ceb0b87c42392ec568aa859397a2a5/docs/05-maintenance/01-recovery.md)备份。不要在旧部署目录重新执行 `prepare.sh`。回退需匹配原程序和升级前备份，并另行核对新增数据与撤权状态。
2. 升级后检查 `/health` 服务和数据库状态、镜像构建提交及[HTTPS 和 WSS 反向代理](https://github.com/xjfyt/LumaPierServer/blob/bcdb4c0982ceb0b87c42392ec568aa859397a2a5/docs/03-config/02-proxy.md)。桌面通道 `/api/desktop/live` 需要 WebSocket 升级和能力声明透传。登录、在线状态与会话需由同一 API 进程处理。
3. 主控、被控都退出旧程序，Windows 从托盘选择「退出」。换用 [LumaPier 桌面版 v0.1.3](https://github.com/xjfyt/LumaPier/releases/tag/v0.1.3) 后重新连接。两端和站点共同协商可用功能。已提供桌面通道的站点和旧端混用时，可能继续走中转或仅传输 JPEG。新版 Windows 免安装包不能代替原有 hbbs 客户端在管理台分发时使用的带启动器基础包。

## 二、从 beta.11 升级后的变化

- **设备和账号**　同一安装实例重新登录后可沿用本站分配的设备号。支持设备目录和个人偏好。Windows 与 macOS 可使用可撤销的桌面登录，符合条件的桌面专用会话按活跃时间续期。使用管理台网页授权时仍受来源会话时限约束。
- **授权与连接**　同账号桌面支持协商局域网、符合条件的跨子网私网及 Tailscale 路径。跨账号协助仍需目标用户逐次确认。直连期间站点 WSS 继续负责授权和信令，断开后会结束会话。中转时服务端可接触画面和输入，请仅使用可信站点。
- **画面和控制**　协商局部更新、滚动复用、带宽目标、接收反馈、H.264 与关键帧恢复。大帧转发期间继续处理反向输入和结束请求。连续预测帧占满四个位置时，给发送任务一次短暂的出队机会，仍维持原有帧数和字节上限。
- **设备工具**　同账号设备可在双方空闲时逐项传输文件或请求电源操作，接收端需确认。快速启动只使用对端明确分享的应用。管理台增加设备视图过渡并支持减少动态效果。

## 三、下载与校验

在目标主机运行 `docker version --format '{{.Server.Arch}}'`。下载匹配架构的一对文件。每份完整离线包包含应用、网页、信令、中继、PostgreSQL 镜像和中文手册。

| Linux 架构 | 部署包 | 校验文件 |
| --- | --- | --- |
| Intel 或 AMD 64 位 | [amd64 离线包](https://github.com/xjfyt/LumaPierServer/releases/download/v0.1.3/LumaPier-Server-linux-amd64.tar.gz) | [amd64 SHA-256](https://github.com/xjfyt/LumaPierServer/releases/download/v0.1.3/LumaPier-Server-linux-amd64.tar.gz.sha256) |
| ARM 64 位 | [arm64 离线包](https://github.com/xjfyt/LumaPierServer/releases/download/v0.1.3/LumaPier-Server-linux-arm64.tar.gz) | [arm64 SHA-256](https://github.com/xjfyt/LumaPierServer/releases/download/v0.1.3/LumaPier-Server-linux-arm64.tar.gz.sha256) |

按[离线部署指南](https://github.com/xjfyt/LumaPierServer/blob/bcdb4c0982ceb0b87c42392ec568aa859397a2a5/docs/02-getting-started/02-offline.md)核对 [SHA256SUMS](https://github.com/xjfyt/LumaPierServer/releases/download/v0.1.3/SHA256SUMS) 和 [BUILDINFO.json](https://github.com/xjfyt/LumaPierServer/releases/download/v0.1.3/BUILDINFO.json)。包内 `REVISION` 和运行时 `/health` 中的 `revision` 应等于 `runs.images.commit`。构建信息顶层的 `revision` 指向包含本说明和校验清单的发行提交。GitHub 自动生成的源码归档不含部署镜像。

## 四、验证与已知问题

- [Windows、Linux 工作区检查](https://github.com/xjfyt/LumaPierServer/actions/runs/51950425642)和 [双架构镜像、离线安装、备份恢复及 OCI 索引检查](https://github.com/xjfyt/LumaPierServer/actions/runs/51950425578)使用同一构建提交。主分支另用 amd64 离线包中的服务程序和 PostgreSQL，分别从 beta.11 离线包创建的 296 库和已有偏好的 297 库结构演练升级，检查重启、桌面协议和安装实例恢复。
- 突发画面超过队列或字节上限时，仍可能请求关键帧。持续低带宽下仍可能出现较长停顿。画面模糊、缩放、代理切换和显卡负载的排查见[桌面版已知问题](https://github.com/xjfyt/LumaPier/blob/204491bd97eea27b88f3acf38f017d10df231198/docs/08-progress/09-known-issues.md)。
- 桌面在线目录、邀请和当前会话依赖单一 API 进程的内存状态。共享数据库不能在多个进程间同步活动连接。重启前先结束会话，复核站点路由和在线设备。
- 自动演练使用合成数据，不代表实际站点的迁移时间。Windows 历史基础包、MariaDB 和 OpenLDAP 的独立验证依赖各自环境。本版不替换现有部署。
