# RustDesk Server Pro 功能和界面验收表

> **状态** — DRAFT · 所有项目均待实测<br>
> **对应代码**<br>
> - `rustdesk` 的 `res/`、`src/hbbs_http/`、`src/rendezvous_mediator.rs`、`src/server/connection.rs` 与 `flutter/lib/models/`<br>
> - 服务端和控制台待 M0 选型。本页描述产品目标。<br>
>
> **维护提示** — 跟进 Pro 版本、界面和菜单调整时固定新版本，并把观察差异、平台限制和实际完成证据分列。<br>
> **最后验证** — 2026-12-12（官方公开材料和客户端源码，未登录 Pro 实例）

## 一、对齐到什么程度

以 [Server Pro 1.8.8](https://github.com/rustdesk/rustdesk-server-pro/releases/tag/1.8.8) 和 [原版客户端 1.5.5](https://github.com/rustdesk/rustdesk/releases/tag/1.5.5) 为基准。选择[各套餐](https://www.rustdesk.com/pricing/?lang=en)公开管理能力的并集，包括 OIDC、LDAP、跨组访问、定制构建。Web 远控也纳入总体目标，单独估算。上游[公开仓库](https://github.com/rustdesk/rustdesk-server-pro)有维护脚本和发布物，完整后台需独立实现和验证。

| 层面 | 验收线 | 证据 |
|---|---|---|
| 官方客户端 | 默认 UI、服务地址配置、登录、地址簿和远控按原版工作 | 官方发行包版本、平台、录像或截图和实际结果 |
| 管理界面 | 同一个身份在相同入口完成相同任务。布局、菜单次序、标签、默认值、提示和确认流程逐页比对，品牌独立 | 同语言、同窗口、同数据、同角色的基准和候选对照 |
| 业务规则 | 可见范围、准入、会话动作、策略实效、审计可查一致 | 脚本返回、客户端观察、受控端结果和审计相互印证 |
| 运营与构建 | 多中继、配置导出、自建构建队列、版本快照、产物和回退可用 | 已恢复的测试部署、实际产物和独立安装结果 |
| 差异登记 | 官方购买、授权中心、官方签名与官方托管构建属于外部服务。拟保留对应设置位置，以本项目版本、容量、构建和签名状态承接 | 明列保留、替代、未验证、平台不适用。该部分不宣称官方服务等价 |

下面的「阶段」见[实施计划](../plans/2026-12-12-implementation.md)。P 为官方对照，X 为独立增强。条目只有在实际业务、权限、界面、升级和文档证据均符合时才关闭。公开文档无法确定的默认值或私有交互，须保留待核状态。

## 二、页面与任务

### 1、欢迎页、身份与组织

以下根据[控制台](https://rustdesk.com/docs/en/self-host/rustdesk-server-pro/console/)、[二步验证](https://rustdesk.com/docs/en/self-host/rustdesk-server-pro/2fa/)、[邮件](https://rustdesk.com/docs/en/self-host/rustdesk-server-pro/smtp/)、[OIDC](https://rustdesk.com/docs/en/self-host/rustdesk-server-pro/oidc/) 和 [LDAP](https://rustdesk.com/docs/en/self-host/rustdesk-server-pro/ldap/)整理。

| 编号 | 功能和验收情景 | 阶段 |
|---|---|---|
| P01 | 控制台登录、退出、个人设置、语言、首次初始化。过期与网络失败有不同提示，普通账号看不到管理操作 | M1 |
| P02 | 欢迎页展示文档、服务地址、公钥、API、配置字符串、Windows 文件名及移动端二维码。分别用全新客户端导入并连到所选环境 | M1 |
| P03 | 用户增查改、备注、显示名、头像、启用、禁用、删除与强制退出。禁用生效后验证客户端、管理页和新建连接 | M1–M2 |
| P04 | 用户组与设备组分别维护。名称、备注、成员、批量增删、组内和有向跨组访问，成员移除后重新计算 | M1–M2 |
| P05 | 邀请、邮件验证、密码重设、TOTP、恢复码、强制二步验证与登录设备管理。核对新设备登录和用户修改资料时的验证 | M4 |
| P06 | SMTP 测试、邀请、通知、告警和 Microsoft 365 OAuth2。用隔离邮件箱验证投递、失败提示与重试 | M4 |
| P07 | OIDC 多提供方、显示名称、回调、客户端轮询、组映射、账号关联及退出。验证拒绝、取消和 1.8.8 的受信受众配置 | M4 |
| P08 | LDAP / AD 连接测试、用户过滤、首次登录建户和同名冲突。官方当前未支持 LDAP 组同步或本地用户直接转 LDAP，扩展另列 | M4 |

### 2、设备、角色与连接权限

按[部署](https://rustdesk.com/docs/en/self-host/client-deployment/)、[访问控制](https://rustdesk.com/docs/en/self-host/rustdesk-server-pro/permissions/)、[管理角色](https://rustdesk.com/docs/en/self-host/rustdesk-server-pro/admin-role/)和[控制角色](https://rustdesk.com/docs/en/self-host/rustdesk-server-pro/control-role/)分开验收。管理员可以编辑设备并不自动推出有权发起远程控制。

| 编号 | 功能和验收情景 | 阶段 |
|---|---|---|
| P09 | 设备列表、在线/离线、最近在线、ID、用户名、主机名、系统版本、客户端版本、归属、组、策略、备注。按组合条件搜索、排序和跨页选择 | M1 |
| P10 | 自动登记和要求显式部署两种模式。新设备、既有设备、同 ID 冲突、预设及变更 ID、停用与删除，逐项检查归属和历史记录 | M1–M2 |
| P11 | `--deploy` 负责允许新设备登记，`--assign` 管理归属与预置。GUI 和脚本单独验证，Android 核对部署对话框 | M2、M5 |
| P12 | 管理角色按全局、个人和指定组划定范围。一个用户获多角色时按范围并集。编辑带查看，分派另算，能看组名未必能看成员 | M2 |
| P13 | 一台设备最多同时指定一个用户和一个设备组。任一有效归属可授权。禁用设备、禁用操作人和设备所属用户被禁用时优先拒绝 | M2 |
| P14 | 组内访问、跨组授权的发起和接收设置。验证单向授权不会自动赋予反向访问权。设备组指定用户与用户组。未分配设备支持包括未登录在内、已登录、仅管理员三种范围 | M2 |
| P15 | 未登录角色、默认角色、自定义角色、停用与重新分派。每个用户一个控制角色，逐项验证继承、启用、禁用及多连接时的远程配置权限 | M2 |
| P16 | 直连、中继、换向与重连按实际路径验证。换向作为独立设置登记，默认遵守访问规则。新连接撤权与当前会话终止分别显示 | M2–M4 |
| P17 | ID、网络范围和服务端全局开关按支持版本验证。受管服务之外的直接 IP 连接单独标明管控边界，不作全局阻断承诺 | M2–M4 |

控制角色的 13 项分别是键鼠、远程打印、剪贴板、文件、音频、摄像头、终端、TCP 隧道、重启、会话录制、阻止本地输入、远程修改设置、隐私模式。每项在支持的设备上对照三态。多人连接时，远程修改设置按「任一禁用优先，其次任一启用，其余随本地」验证。官方要求被控端至少 1.4.5，Android 被控暂不支持此角色。隐私模式要客户端至少 1.4.7、Pro 至少 1.8.7。旧端不具备强制能力时应明确标注，对要求硬限制的受管连接采用拒绝或升级提示，不能只隐藏按钮。

### 3、通讯录、策略和审计

按[通讯录](https://rustdesk.com/docs/en/self-host/rustdesk-server-pro/address-book/)、[策略](https://rustdesk.com/docs/en/self-host/rustdesk-server-pro/strategy/)、[高级设置](https://rustdesk.com/docs/en/self-host/client-configuration/advanced-settings/)与[审计日志](https://rustdesk.com/docs/en/self-host/rustdesk-server-pro/audit-logs/)验证。

| 编号 | 功能和验收情景 | 阶段 |
|---|---|---|
| P18 | 个人、共享及旧版通讯录。增删改查、导入、备注、别名、标签颜色、标签交集、无标签、分页及回收站。恢复条目不重复建机 | M1–M3 |
| P19 | 只读、读写、完全控制。按用户、用户组、所有人顺序取最具体规则。验证再共享、重命名、删除、撤销，以及设备级优先于簿级的共享设置 | M2 |
| P20 | 共享仅影响该通讯录。原版保存和同步行为须用专用测试资料独立验证。移出通讯录后仍保留设备，通讯录可见性与连接准入分开 | M2–M3 |
| P21 | 策略创建、复制、编辑、启停、分配、取消与实际命中数。设备优先于用户，用户优先于设备组。命中策略停用后停止受管，不能自动套用下一级 | M2 |
| P22 | 强制覆盖、策略、用户、默认四层配置。验证空值、修改、撤销、手工再改、离线恢复、版本不支持和禁止通过心跳设置的字段 | M2 |
| P23 | 连接审计包含双方、操作者、类型、时间、时长、备注和状态。会中和结束时补备注。断开需确认、主控有提示、得到会话结束证据 | M3 |
| P24 | 单独文件传输、桌面复制粘贴文件、方向、数量和大小。多文件详情核对最大十项，保留真实总数 | M3 |
| P25 | 告警和控制台操作记录。管理员、委派运维和普通用户查看范围不同。删除设备后仍能检索历史 | M3 |
| P26 | 各日志页按当前筛选及显示时间导出 CSV，每次最多 1,000 条，支持按时间分批。保留天数为 0 时无限期，其他值按小时清理，先显示影响范围 | M3 |

### 4、集成、节点与发布

参照[官方工具](https://rustdesk.com/docs/en/self-host/rustdesk-server-pro/console/#python-cli-management-tools)、[中继管理](https://rustdesk.com/docs/en/self-host/rustdesk-server-pro/relay/)、[客户端配置](https://rustdesk.com/docs/en/self-host/client-configuration/)和[版本记录](https://github.com/rustdesk/rustdesk-server-pro/releases)。

| 编号 | 功能和验收情景 | 阶段 |
|---|---|---|
| P27 | 设置页管理 API 授权和撤销，核对设备、审计、用户、组、策略、通讯录、管理角色、控制角色八类范围。9 个官方脚本读写均有业务结果 | M1–M3 |
| P28 | 中继清单、在线、地理或网段配置、位置覆盖、自动选择和节点失效回退。记录实际节点。强制中继单独复核 | M3–M4 |
| P29 | WebSocket、WSS、WebRTC 协商、ICE / TURN 及传统路径回落。客户端和服务端分别声明支持版本，传输方式按真实会话登记 | M4 |
| P30 | 其他设置、密钥状态、部署要求、会话并发与容量。对照公开版本核验 TCP HTTP 代理开关等高级选项，自建版不接官方计费系统 | M4 |
| P31 | 定制模板、应用名称、图标、预置服务器、默认和覆盖设置、方向与可见功能、版本搜索、历史快照。区分配置导出与真正打包 | M5 |
| P32 | 构建、取消、失败重试、下载、校验、升级、回退。先 Windows x64，再 Win ARM64、macOS、Linux、Android。iOS 保留现有客户端兼容，打包范围按官方支持和签名条件另核 | M5 |
| P33 | 浏览器远控独立交付。控制台能拉起本地应用后，再验证浏览器内桌面、输入、剪贴板、文件、音频、断线恢复及权限一致性 | W |

## 三、官方界面如何复核

公开[首页截图](https://rustdesk.com/docs/en/self-host/rustdesk-server-pro/console/images/console-home.png?v2=)能确认深色顶栏、账户和语言入口、左侧导航、浅色选中行、主区配置卡和复制按钮。基于该结构实现本项目界面。截图跨版本，不据单张旧图推断 1.8.8 全部菜单。

| 对照对象 | 首批逐项记录 | 权限或状态抽样 |
|---|---|---|
| [欢迎页](https://rustdesk.com/docs/en/self-host/rustdesk-server-pro/console/) | 布局、入口顺序、部署信息、复制、二维码 | 新装、已配置、非管理员 |
| [设备](https://rustdesk.com/docs/en/self-host/rustdesk-server-pro/permissions/images/device-assignment.png) | 列顺序、搜索、分派、批量选择、详情、确认弹窗 | 未分配、组内、停用、跨页选择 |
| [用户组](https://rustdesk.com/docs/en/self-host/rustdesk-server-pro/permissions/images/user-group-access.png) | 方向、勾选、保存后的对应显示 | 单向访问、撤销及冲突 |
| [策略](https://rustdesk.com/docs/en/self-host/rustdesk-server-pro/strategy/images/strategy_menu.png) | 设置层级、编辑区、命中数、覆盖提示 | 已停用和离线目标 |
| [共享通讯录](https://rustdesk.com/docs/en/self-host/rustdesk-server-pro/address-book/images/web-console-addressbook-devices.png) | 导入、标签、别名、权限、回收站 | 只读与完全控制 |
| [审计](https://rustdesk.com/docs/en/self-host/rustdesk-server-pro/audit-logs/images/connection-log-page.png) | 日期筛选、操作列、抽屉、导出、断开确认 | 活跃、已结束、无权查看 |
| 身份、角色、令牌、生成器与其他设置 | 字段、必填项、顺序、错误文案、禁用态、返回位置 | 仍需同版本可用环境或经授权的脱敏截图核实 |

默认对照中文、英文，1366×768 和 1920×1080，使用相同缩放、固定样例和相同权限。每页至少有正常、空、无权、失败四种状态。记录入口到结果的点击顺序、页面变化和行为差异。未拿到同版本证据时只写「依据公开图实现，待同版核验」。扩展放到设备页的独立视图、现有页次级入口或默认关闭的扩展区，不改变传统客户端首页。

## 四、单独记录的增强

| 编号 | 增强 | 边界 |
|---|---|---|
| X01 | CrossDesk 在线、受控、会话、日活及状态墙 | 无画面，首版可实现。指标口径见[架构方案](2026-12-12-architecture-design.md) |
| X02 | 容量、设置来源、冲突提示、清理预览、恢复 | 归入 M3，避免另起管理门户 |
| X03 | 本次仅观看、静音、质量详情、诊断导出 | 独立小改，默认关闭，保留原偏好 |
| X04 | 真正的多路桌面墙和已授权批量分发 | 单独试验、单独预算，先只看后显式接管 |
| X05 | 集中录像、计划报表、LDAP 后台组同步、临时邀请、配对设备 | 保留需求，未以官方 Pro 内置功能计入主线承诺 |

[返回文档中心](../../README.md) · [接口清单](2026-12-12-api-compatibility-design.md) · [验证方案](2026-12-12-validation-design.md)
