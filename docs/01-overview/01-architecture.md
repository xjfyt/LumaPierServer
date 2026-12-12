# 组件和版本

> **状态** — CURRENT · 0.1 试用版<br>
> **对应代码** — `deploy/compose.yaml`、`deploy/start.sh`、`crates/server/src/http/router.rs`<br>
> **维护提示** — 更新母版、协议边界、存储或运行平台后修订。<br>
> **最后验证** — 2026-12-13

## 一、运行关系

| 层 | 当前组件 | 边界 |
| --- | --- | --- |
| Windows 接入 | [光渡启动器 0.1.0](https://github.com/xjfyt/lumapier/tree/c3f89577cc156f8d19ea1b1106b8aeb63cd12c68/tools/lumapier-windows) 配套 RustDesk 1.5.5 | 启动器检查公钥、管理接口和运行文件，提供网页入口和本地诊断。远程会话由原版 RustDesk 建立。 |
| 多平台源码包 | [Windows、macOS、Linux、Android 和 iOS 构建说明](https://github.com/xjfyt/lumapier/blob/master/docs/06-build/02-source.md) | 按系统、架构选包。管理台预配下载只接受带光渡启动器的基础包。 |
| 管理台 | React、Kumo、TypeScript 和 Rust Axum | 管理员通过 `/_admin/` 管理身份、授权和日志，客户端走 `/api/`。 |
| 管理后台 | [dockers-x Console 0.2.66 基线](https://github.com/dockers-x/rustdesk-console/tree/15a73c145a9cadd194c00d6494da66a8bb01adb6) | 为兼容上游，二进制仍名为 `rustdesk-console`，健康接口中的 revision 用于区分光渡构建。 |
| 信令和中继 | [dockers-x Server 0.2.68](https://github.com/dockers-x/rustdesk-server/releases/tag/v0.2.68) 的 hbbs、hbbr | 配对身份、直连协商、中继和受管连接准入。原生直连成功后画面流量不经过管理 API。 |
| 存储 | PostgreSQL 17.10、信令本地 SQLite、持久化目录 | PostgreSQL 存管理业务和审计。hbbs 的 `db_v2.sqlite3` 只维护协议索引。信令密钥、TOTP 密钥和文件另行持久化。 |

## 二、一次连接

1. 被控端通过自建服务器登记并上报设备信息。管理员核对实体，绑定用户或设备组。
2. 主控端登录后获取可见组、设备或通讯录。hbbs 对新受管连接回查账号和目标设备，再决定是否继续协商。
3. 被控端按照自身设置确认连接。管理员角色和控制角色分别限制管理操作与会话内能力。
4. 客户端心跳上报活动连接，连接和文件事件进入各自审计。后台发出的断开请求通过心跳送达。结束事件和新快照用于核验结果。

## 三、可替换边界

部署将信令和管理 API 放在同一容器，授权回查使用容器回环。数据库在独立容器，未发布数据库端口。生产环境若拆分信令与 API，需要同时调整回查服务、证书和信任配置。当前 [CrossDesk 借鉴](../07-inspired/projects/crossdesk.md) 涉及设备状态墙、趋势和接入检测，未引入第二套远控协议栈。

## 四、版本核对

附件名里的架构对应运行 Docker 的 Linux 主机。应用镜像和数据库镜像分开，按同一目标架构打入离线包。控制台版本沿用上游 `v0.2.66`，具体代码以 `/health` 中的 `revision` 为准。管理库结构版本从 293 升至 294，新增策略版本、回报状态和变化时间三个可空字段，保留原先的托管键。新版本首次启动前请完成[备份和恢复演练](../05-maintenance/01-recovery.md)。

[返回文档中心](../README.md)
