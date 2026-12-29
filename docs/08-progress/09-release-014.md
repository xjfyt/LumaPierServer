# LumaPierServer 服务端 v0.1.4

> **状态** — CURRENT · 正式版说明，下载附件以 [GitHub 发行页](https://github.com/xjfyt/LumaPierServer/releases/tag/v0.1.4) 为准<br>
> **对应代码** — [服务端与镜像构建提交](https://github.com/xjfyt/LumaPierServer/commit/7d3ae23f1e9ac1e1486d983956ae52935820183d) `7d3ae23f1e9a`<br>
> **维护提示** — 切换前请在隔离环境核对备份、恢复、管理员访问和客户端授权。<br>
> **最后验证** — 2026-12-29（本地隔离验证及托管作业入口见第四节）

## 一、升级顺序

**先结束会话并备份，再升级服务端，最后更新参与连接的客户端。** 从 v0.1.3 升级沿用管理库 298 和 PostgreSQL 17，无新增数据库迁移。早于 298 的站点应先在独立恢复副本演练迁移，核对用户、归属、个人偏好、设备编号和登录记录。

1. 在原部署目录按[备份和回退指南](https://github.com/xjfyt/LumaPierServer/blob/v0.1.4/docs/05-maintenance/01-recovery.md)保存原镜像、站点配置、信令身份及数据库。不要在已有部署目录重新运行 `prepare.sh`。回退时配套恢复原程序和备份，并复核备份后的新数据及撤权状态。
2. 升级后检查 `/health` 的服务、数据库和构建提交。按[代理说明](https://github.com/xjfyt/LumaPierServer/blob/v0.1.4/docs/03-config/02-proxy.md)保留 `/api/desktop/live` 的 WebSocket 升级、认证头和移动能力声明。把同一站点的桌面设备和实时请求交给同一个 API 进程。
3. 完全退出旧桌面程序，Windows 需从托盘选择「退出」。从 [LumaPier 客户端发行页](https://github.com/xjfyt/LumaPier/releases)核对对应平台的可用版本。手机与 Windows 连接需两端都支持相应模式。仅升级服务端不会让旧应用获得控制能力。

## 二、从 v0.1.3 升级后的变化

- **手机找电脑**　同一站点和账号下，Android、iOS 可查询 Windows 设备的在线状态、可用连接方式和占用情况。观看、操作、只读副屏分别请求，均需电脑本次确认。副屏要求电脑提供独立的扩展显示器，无可用副屏时不会改发主屏。
- **电脑连接 Android**　手机主动在前台开启接听，Windows 按编号发出邀请。新版手机与站点均支持分段授权时，手机在 35 秒内接受后，另有 45 秒完成系统授权。未获相应权限不能接收画面或输入。当前不支持 Windows 控制 iOS。
- **直连和回退**　支持移动直连的设备可在授权后尝试私有 IPv4 局域网 TLS 连接。协商期间可接收只读预览，直连失败时回到站点中转。站点 WSS 始终负责授权和撤销，断开后会话结束。手机登录记录可在桌面「登录设备」中单独撤销。
- **管理台与网页**　总览分开展示当前 API 进程的桌面实时数据和原有设备统计。移动布局优先展示设备状态和常用操作，选中设备后才显示批量工具。网页连接页改进了设备选择、连接进度与失败反馈。

## 三、下载与校验

在部署主机运行 `docker version --format '{{.Server.Arch}}'`，选择匹配架构的部署包与校验文件。两份离线包都包含应用、网页、信令、中继、PostgreSQL 镜像及中文手册。

| Linux 架构 | 部署包 | 校验文件 |
| --- | --- | --- |
| Intel 或 AMD 64 位 | [amd64 离线包](https://github.com/xjfyt/LumaPierServer/releases/download/v0.1.4/LumaPier-Server-linux-amd64.tar.gz) | [amd64 SHA-256](https://github.com/xjfyt/LumaPierServer/releases/download/v0.1.4/LumaPier-Server-linux-amd64.tar.gz.sha256) |
| ARM 64 位 | [arm64 离线包](https://github.com/xjfyt/LumaPierServer/releases/download/v0.1.4/LumaPier-Server-linux-arm64.tar.gz) | [arm64 SHA-256](https://github.com/xjfyt/LumaPierServer/releases/download/v0.1.4/LumaPier-Server-linux-arm64.tar.gz.sha256) |

按[离线部署指南](https://github.com/xjfyt/LumaPierServer/blob/v0.1.4/docs/02-getting-started/02-offline.md)核对 [SHA256SUMS](https://github.com/xjfyt/LumaPierServer/releases/download/v0.1.4/SHA256SUMS) 与 [BUILDINFO.json](https://github.com/xjfyt/LumaPierServer/releases/download/v0.1.4/BUILDINFO.json)。包内 `REVISION` 和运行时 `/health` 返回的 `revision` 应等于 `runs.images.commit`。构建信息顶层的 `revision` 指向带有发布清单与本说明的发行提交。GitHub 自动生成的源码归档不含部署镜像。

## 四、验证与限制

- [工作区检查](https://github.com/xjfyt/LumaPierServer/actions/runs/52487782908)与[双架构镜像、离线部署及备份恢复](https://github.com/xjfyt/LumaPierServer/actions/runs/52487782807)对应同一构建提交。正式版另有[发行预检和管理库升级演练](https://github.com/xjfyt/LumaPierServer/actions/workflows/lumapier-release.yml)。
- [本地隔离验证](https://github.com/xjfyt/LumaPierServer/blob/v0.1.4/docs/08-progress/05-current.md)使用合成账号、帧和输入，覆盖旧版观看、授权拒绝与撤销、移动双向请求、副屏及回退。实际手机系统弹窗、无线链路性能与扩展屏驱动插拔仍需现场验证。
- 手机会话只传完整 JPEG，不开放文件、应用启动和电源操作。站点可接触中转画面和输入，已确认文本也经站点发送，请仅连接可信站点。更多边界见[平台说明](https://github.com/xjfyt/LumaPierServer/blob/v0.1.4/docs/11-hosts/01-support.md)。
