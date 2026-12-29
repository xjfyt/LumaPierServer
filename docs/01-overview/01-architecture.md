# 组件和版本

> **状态** — CURRENT · 0.1 系列<br>
> **对应代码** — `deploy/compose.yaml`、`deploy/start.sh`、`crates/server/src/http/router.rs`、[会话限制](../../crates/server/src/services/device_admission.rs)、[启动迁移](../../crates/server/src/bootstrap.rs)<br>
> **维护提示** — 更新母版、协议边界、存储或运行平台后修订。<br>
> **最后验证** — 2026-12-29（核对配套版本、桌面接口和迁移，历史验收按原日期）

## 一、运行关系

| 层 | 当前组件 | 边界 |
| --- | --- | --- |
| LumaPier 桌面版 v0.1.4 | [设备目录](../../crates/server/src/http/desktop_devices.rs)和[实时通道](../../crates/server/src/http/desktop_live.rs) | API 进程为登录实例分配 ID，按账号返回目录。被控端接受后，同账号可协商局域网直连，也可由同一进程中转。 |
| 同账号手机会话 | [移动授权和选路](../../crates/server/src/http/desktop_live/hub/mobile.rs) | 自 v0.1.4 起，手机可向 Windows 申请观看、操作和只读副屏。Windows 也可向主动接听的 Android 发出邀请。手机不作为电脑列入目录。 |
| Windows 接入 | [LumaPier 启动器 0.1.0](https://github.com/xjfyt/LumaPier/tree/c3f89577cc156f8d19ea1b1106b8aeb63cd12c68/tools/lumapier-windows) 配套 RustDesk 1.5.5 | 启动器检查公钥、管理接口和运行文件，提供网页入口和本地诊断。远程会话由原版 RustDesk 建立。 |
| 多平台源码包 | [Windows、macOS、Linux、Android 和 iOS 构建说明](https://github.com/xjfyt/LumaPier/blob/master/docs/06-build/02-source.md) | 按系统、架构选包。管理台预配下载只接受带 LumaPier 启动器的基础包。 |
| 管理台 | React、Kumo、TypeScript 和 Rust Axum | 管理员通过 `/_admin/` 管理身份、授权和日志，客户端走 `/api/`。 |
| 网页远控 | [新版入口与经典版](../02-getting-started/01-deploy.md) | 主分支的 `/webclient/` 使用客户端账号。选择设备后在当前标签页一次性跳转至 `/webclient/viewer.html`。`/webclient/index.html` 保留经典版。访客授权独立。 |
| 管理后台 | [dockers-x Console 0.2.66 基线](https://github.com/dockers-x/rustdesk-console/tree/15a73c145a9cadd194c00d6494da66a8bb01adb6) | 为兼容上游，二进制仍名为 `rustdesk-console`，健康接口中的 revision 用于区分 LumaPier 构建。 |
| 信令和中继 | [dockers-x Server 0.2.68](https://github.com/dockers-x/rustdesk-server/releases/tag/v0.2.68) 的 hbbr，按[配套构建](../../deploy/signal/Dockerfile)编译的 hbbs | 配对身份、直连协商、中继和受管连接准入。原生直连成功后画面流量不经过管理 API。 |
| 存储 | PostgreSQL 17.10、信令本地 SQLite、持久化目录 | PostgreSQL 存管理业务和审计。hbbs 的 `db_v2.sqlite3` 只维护协议索引。信令密钥、TOTP 密钥和文件另行持久化。 |

## 二、一次连接

[桌面协议](../10-developer-api/01-contract.md)通过 WSS 保持授权。站点和两端均支持 v2 时，同账号设备优先尝试在同一私有 IPv4 子网内建立加密 QUIC 连接。两端均为 v0.1.3 或 v0.1.4 时还可尝试[受限的跨子网和 Tailscale 路径](../03-config/01-network.md)。直连不可用、跨账号或与 v0.1.1 混用时通过 WSS 中转，服务端可见中转内容。快速启动通过 WSS 请求同账号目标电脑已授权的应用目录。服务端只转发目录，授权记录和应用路径保留在目标电脑。应用启动还需进入控制会话并重新检查授权。文件和电源请求走独立的 WSS 消息，两端空闲且目标用户手动同意后才可继续。

以下流程和第三节的控制角色适用于使用 hbbs 的设备。

1. 被控端通过自建服务器登记并上报设备信息。管理员核对实体，绑定用户或设备组。
2. 主控端登录后获取可见组、设备或通讯录。hbbs 对新受管连接回查账号和目标设备，再决定是否继续协商。
3. 被控端按照自身设置确认连接。管理员角色和控制角色分别限制管理操作与会话内能力。
4. 客户端心跳上报活动连接，连接和文件事件进入各自审计。后台发出的断开请求通过心跳送达。结束事件和新快照用于核验结果。

## 三、控制角色能限制什么

主分支配套 hbbs 在 `MUST_LOGIN=Y` 的受管连接中传递 13 项禁用设置。管理员可在「控制角色」和用户的「个人限制」中分别设置。新连接取两者的并集，只计算已启用的角色。关闭个人开关只解除该项个人限制，角色或被控端仍可禁止操作。控制角色不能授予连接权限，也不能绕过被控端确认。

| 类别 | 可禁止的操作 |
| --- | --- |
| 输入与数据 | 键鼠操作、远程打印、剪贴板、文件传输 |
| 媒体与隐私 | 传输音频、访问摄像头、会话录制、隐私模式 |
| 系统操作 | 访问终端、TCP 隧道、远程重启、屏蔽被控端输入、远程修改设置 |

**升级时先核对信令和被控端版本。** 未加[配套补丁](../../deploy/signal/denials.patch)的上游 hbbs 0.2.68 仅接受键鼠、剪贴板和文件传输三项，收到其余禁用项会拒绝整条连接。限制需要支持相应能力的桌面被控端执行。旧客户端可能忽略限制，直接输入 IP 连接和 Android 被控端不在适用范围。管理台显示的合并结果不能证明终端已执行，部署前请逐项验证。

## 四、可替换边界

部署将信令和管理 API 放在同一容器，授权回查使用容器回环。数据库在独立容器，未发布数据库端口。生产环境若拆分信令与 API，需要同时调整回查服务、证书和信任配置。当前 [CrossDesk 借鉴](../07-inspired/projects/crossdesk.md) 涉及设备状态墙、趋势和接入检测，不涉及新版桌面实时通道。

## 五、版本核对

附件名里的架构对应运行 Docker 的 Linux 主机。应用镜像和数据库镜像分开，按同一目标架构打入离线包。控制台版本沿用上游 `v0.2.66`，具体代码以 `/health` 中的 `revision` 为准。新版本首次启动前请完成[备份和恢复演练](../05-maintenance/01-recovery.md)，保留旧镜像和升级前的数据副本。

| 管理库迁移 | 变动与复核重点 |
| --- | --- |
| 293 → 294（beta.9） | 新增策略版本、回报状态和变化时间三个可空字段，保留原先的托管键。 |
| 294 → 295（主分支） | `control_roles` 新增可空整数列 `extra_denies`，保存额外十项禁用设置。旧记录的空值表示没有额外禁用，原三项保留。升级后对照原有用户和角色检查合并结果。 |
| 295 → 296 | `audit_conns.audit_instance` 可空，旧记录保留空值。为同号会话查找、回执过期、离线扫描与最近心跳建立四个索引。大表建索引可能阻塞写入，先在隔离副本评估维护窗口。 |
| 296 → 297（主分支） | 新增按账号和设备行保存的[个人设备偏好](../04-modules/02-device-preferences.md)。首次升级只建表。导入单独预览和确认，保留旧记录。 |
| 297 → 298 | 新增 `desktop_devices`，按账号和安装标识唯一，同站设备 ID 唯一。为 `login_logs.user_token_id` 建索引。旧登录和 `peers` 不会自动转成桌面设备。 |

管理库结构版本与 PostgreSQL 版本相互独立。需要回退时，用升级前备份与对应旧镜像在独立目录恢复，不要将旧程序直接指向已迁移的库。

[返回文档中心](../README.md)
