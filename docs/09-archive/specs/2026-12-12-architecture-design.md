# 服务端架构、开源选型与客户端边界

> **状态** — DRAFT · 首选方案等待两组真实联调<br>
> **对应代码**<br>
> - `rustdesk` 的 `src/client.rs`、`src/rendezvous_mediator.rs`、`src/server/`、`libs/base/`、`flutter/lib/`<br>
> - `crossdesk` 的 `docs/connection-architecture.md`、`docs/deskhub.md`、`apps/desktop/src/gui/features/gallery/`<br>
>
> **维护提示** — 更换服务端母版、升级协议、引入管理或会话能力时重做相关取舍和回归范围。<br>
> **最后验证** — 2026-12-12（源码及上游发布资料，未编译、未部署）

## 一、为什么先做后台

本地 RustDesk 是完整客户端工程。`src/server/` 服务于被控设备的捕获、授权、音视频和输入。[独立的 rustdesk-server](https://github.com/rustdesk/rustdesk-server) 提供 ID 信令 `hbbs` 和中继 `hbbr`。在客户端项目中扩写 `src/server/` 无法得到所需的集中管理系统。

客户端本身已有 [Flutter 账户](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/flutter/lib/models/user_model.dart)、[地址簿](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/flutter/lib/models/ab_model.dart)、[分组](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/flutter/lib/models/group_model.dart)、[心跳和策略](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/src/hbbs_http/sync.rs)、[权限接收](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/src/rendezvous_mediator.rs#L710-L730) 与[受控端执行](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/src/server/connection.rs#L2857-L2888)。先让官方发行包直接使用自建后台，能及早识别协议错位，同时降低今后合并上游的成本。

仅在 OSS 外加一个管理网页不能覆盖完整权限。[OSS 1.1.16 信令](https://github.com/rustdesk/rustdesk-server/blob/1.1.16/src/rendezvous_server.rs)与[后续主线的转发](https://github.com/rustdesk/rustdesk-server/blob/691a45e851f68fd7144d5936990a7f7eab9278b4/src/rendezvous_server.rs#L86-L96)没有提供本方案需要的完整角色下发与 WebRTC 信令。管理服务器决定新建连接的授权范围，配套信令负责执行，受控端负责会话动作。直接 IP 路径不经过相同入口，须另列平台限制。

## 二、候选与决策规则

### 1、比较结论

以保持官方方式管理为首要目标，先验证 A，同时拿 B 做对照。公开支持声明、源码已出现、真实客户端已通过是三个不同状态。

| 候选 | 可优先复用 | 必须补齐或验证 | 取舍 |
|---|---|---|---|
| A · [dockers-x Server v0.2.68](https://github.com/dockers-x/rustdesk-server/releases/tag/v0.2.68) + [Console v0.2.66](https://github.com/dockers-x/rustdesk-console/releases/tag/v0.2.66) | Rust、Axum、SeaORM、React；个人/共享地址簿、策略、部署、审计、自带管理界面、配套信令。9 个管理脚本中 50/65 有同名方法和路径 | 两类角色的 15 项缺口、控制台审计空页、禁用策略语义、实际授权范围、完整 WebRTC 和构建服务 | 首选。先跑固定组合，保持版本可追溯 |
| B · [RD Panel v0.27.0](https://github.com/bropines/rdpanel/releases/tag/v0.27.0) + [配套 Rust 服务端](https://github.com/bropines/rustdesk-server/tree/rdpanel) | Go、React、Rust；连接前授权、动态在线状态、WebRTC、身份集成、契约测试和 rdweb | 管理 API 使用自有前缀，同路径 7/65。控制角色只收紧、按规则取用，策略缺用户层，换向与录像需核实端到端 | 对照及备选。若 A 的连接和维护成本过高，测算 B 加官方管理适配层的成本 |
| C · [databk Console 1.14.0](https://github.com/databk/rustdesk-console/releases/tag/1.14.0) + [Server 1.2.0](https://github.com/databk/rustdesk-server/releases/tag/1.2.0) | NestJS、TypeORM、独立 Web UI；节点管理、策略、构建任务、Web 网关 | 浏览器授权不能证明原生路径也被管理，需单独验证 | 借鉴节点和构建调度，避免再运行一套账号系统 |
| D · [lejianwen](https://github.com/lejianwen/rustdesk-api/tree/v2.7)、[kingmo888](https://github.com/kingmo888/rustdesk-api-server) | 旧版 API、地址簿、轻量部署与迁移经验 | 对当前 1.5.5 的三态角色、设备准入和实际会话限制无本轮完整证据 | 旧数据/旧协议参考，无需并入主线 |
| E · 官方 OSS + 全新管理服务 | 最接近通信上游、易界定改动 | 重做账户到控制台、授权和信令桥接、迁移工具 | 只有 A/B 均难以维护才启动，重估工作量，不沿用主线工期 |

[接口清单](2026-12-12-api-compatibility-design.md)逐条列出交集。A 的[镜像配对](https://github.com/dockers-x/rustdesk-server/blob/v0.2.68/docker/Dockerfile#L1)已钉住 Console 版本。B 的发行镜像、信令提交和分支 HEAD 应分别记录，不能把新分支的代码计入旧镜像。更多来源见[借鉴总览](../../07-inspired/00-overview.md)。

### 2、四处要直接改造的语义

| 观察证据 | 产品后果 | 实施选择 |
|---|---|---|
| [A 的候选遍历](https://github.com/dockers-x/rustdesk-console/blob/v0.2.66/crates/server/src/services/strategy.rs#L406-L453)跳过禁用项，另有全局默认。[官方说明](https://rustdesk.com/docs/en/self-host/rustdesk-server-pro/strategy/)命中后停用即不受管 | 设备策略停用后可能意外套用组策略 | 先确定归属，再判断启用状态。全局默认移至显式扩展。列表、预览和心跳使用同一结果 |
| [A 管理脚本的审计适配](https://github.com/dockers-x/rustdesk-console/blob/v0.2.66/crates/server/src/http/pro_api.rs#L874-L879)返回空集合 | 页面有日志，脚本却可能查不到 | 读同一审计存储，统一操作者范围、筛选、分页和导出，使用有记录样本 |
| [B 策略](https://github.com/bropines/rdpanel/blob/v0.27.0/internal/store/strategies.go#L202-L232)缺少用户层，[B 角色](https://github.com/bropines/rdpanel/blob/v0.27.0/docs/acl-policy.md#3-enforcement)按规则收紧 | 地址簿与登录通过仍无法推导授权对齐 | 采用官方分开的五类规则。候选的连接执行逻辑只作为接入参考 |
| [客户端策略过滤](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/src/hbbs_http/sync.rs#L312-L361)限制 ICE 和信任等选项，[A 信令文档](https://github.com/dockers-x/rustdesk-server/blob/v0.2.68/docs/client-capabilities.md#not-implemented-here)指出 WebRTC 不完整 | 报告下发成功或远程桌面打开，都可能仍在旧传输上 | 区分配置支持、信令协商、实际传输和回退原因。保留客户端信任边界，先用现有部署方式 |

### 3、选型如何收口

M0 使用相同数据和原版 Windows 客户端，分别记录每项通过、可局部修正、需跨组件重构、证据不足。评分为业务语义 30、受管连接执行 25、上游维护和构建 15、管理 API 及数据迁移 15、界面改造 10、部署运维 5。每项用真实任务通过比例计分，证据不足不记通过。得分只用于排序。

优先选择能在同一事实来源下做授权、能由源码稳定构建、能回退并保持原版可用的方案。连接放行与后台授权长期无法统一、核心依赖没有可维护源码或迁移会丢失设备归属时，停止采用该候选。若差距不到 5 分，比较修复清单人日及维护分叉规模。两个都不合格时保留官方客户端，切换 E，先报告重估结果。

## 三、建议的运行结构

先用一个模块化管理服务、现有信令与中继进程、静态控制台、一套管理数据库。按需要加入独立构建执行器和网页远控资源。保留上游运行时存储，禁止多个后台写入同一业务对象。

| 部件 | 负责 | 关键约束 |
|---|---|---|
| React 管理台 | 官方风格导航、表格、筛选、抽屉、权限化操作、任务状态 | 复用候选框架与表单。统一组件外观，逐页对照。额外面板可关闭 |
| 客户端与管理 API | 原版客户端、官方管理脚本和控制台内部接口 | 共享领域规则，保留各调用方响应格式；新增内部接口独立命名，避免与官方路径冲突 |
| 身份与权限 | 用户、组、角色、身份源、授权和策略解析 | 所有入口调用同一组业务判定。按作用域查数据，再统计总数和导出 |
| `hbbs` | 注册、在线、ID 建连、目标授权、控制权限传递、节点选择 | 强制受管场景授权服务不可用时明确拒绝新连接。常规非受管兼容模式单独约定 |
| `hbbr` | 中继转发与节点运行指标 | 不读取管理库来猜权限，不把中继流量当作全量会话统计 |
| 管理库 | 用户、归属、通讯录、策略、角色、配置、审计和构建元数据 | M0 用候选缺省 SQLite 快速对照。主线拟使用 PostgreSQL，按实测决定是否同时维护 SQLite 个人版 |
| 后台任务与构建执行器 | 邮件、清理、导出、构建与产物保存 | 首期用现有任务机制。签名在隔离构建环境完成，管理 API 只持有任务状态和有限期产物信息 |
| 监控与恢复 | API、信令、中继、任务、数据库和配置版本 | 先用候选健康检查及结构化日志。无跨机规模证据时暂不添加独立消息中间件和集群 |

### 1、数据怎样归属

- 操作人、设备和组各有稳定内部标识，展示 ID 可变。设备所属用户、设备组、通讯录条目和当前连接分别建关系。改 ID 后历史审计仍能通过旧 ID 或关联对象定位。
- 管理角色决定「能管什么」，连接规则决定「能连谁」，控制角色决定「连上能做什么」，策略决定「设备设置如何同步」，通讯录决定「目录里能看和编辑什么」。每项分别记录来源、作用域、决策和时间。管理员操作要能解释来自哪个角色。
- 策略记录配置版本、分配目标和目标实际命中数。界面将「已保存」「已返回」「设备回报版本」「已验证效果」拆开。无法从原版获知的字段展示未知。禁用不意味着本地旧值自动复原，撤销、显式清空与用户手工修改分别验证。
- 审计独立记录控制台操作和客户端上报，保留来源、事件时间、接收时间与可关联标识。保留历史所需的最小快照，不能通过删除设备关联删除日志。初期只做合成数据，不把真实资料、敏感内容或内网参数写到公开仓库。

### 2、两条要优先贯通的业务流程

1. 管理员建两个组并授权，普通用户在原版客户端看到个人和共享簿，发起一次受管会话。管理 API 检查身份、归属和目标，信令传递权限，受控端执行本次动作限制。确认连接记录和实际体验一致。移除授权后核实新会话结果。
2. 管理员把设备、用户和设备组各指向不同策略。预览与心跳选中同一条。设备回报后核对 UI 值和实际行为，再停用最高优先级策略、取消分配、恢复网络，核对每一步。后台不伪造当前值。

## 四、CrossDesk 取舍

[CrossDesk 的连接架构](https://github.com/kunkundi/crossdesk/blob/58378cca5629abb7dc884df5827bc9ddecab321c/docs/connection-architecture.md)以 C++、MiniRTC、WSS、ICE 和媒体轨道为基础。RustDesk 使用自身消息协议并可经 WebRTC 数据通道承载。两边都提到 WebRTC 不代表协议互通。两套客户端和服务端不做运行时混搭。

| 范围 | 处理方式 | 验收或降级 |
|---|---|---|
| 多屏、文件、剪贴板、传输质量、隐私模式、直连 | 先验收 RustDesk 现有能力和界面。在相同硬件、分辨率和网络下比较后再决定是否补功能 | 144 FPS、特定编解码和 GPU 加速只在实测设备上声明 |
| 设备状态墙 | 设备列表增加可切换视图、分组、筛选、最近时间和打开客户端 | 使用[现有 URI 入口](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/flutter/lib/common.dart#L2485-L2535)，仅带必要 ID。未安装可复制 ID，无桌面截图 |
| 连接统计与配置体验 | 引入[后台指标及清理预览](https://github.com/kunkundi/crossdesk-server/blob/f3bf658454440ee2f2831b4b2e7c50c4eee87790/docs/ADMIN.md)，显示配置来源和编辑冲突 | 缺数据为未知。清理实施前重算，避免清理刚恢复在线的设备 |
| 本次仅观看、静音、诊断导出 | 用独立入口，使用会话临时选项，优先复用现有界面与连接模型 | [原选项会写偏好](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/src/client.rs#L3292-L3348)，[同类窗口会复用会话](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/src/flutter.rs#L2058-L2069)。做不到隔离时关闭入口 |
| 真正的[桌面墙](https://github.com/kunkundi/crossdesk/blob/58378cca5629abb7dc884df5827bc9ddecab321c/docs/deskhub.md) | 先 Windows 4 路、再 9 路。只读预览、前台优先、离屏暂停、显式接管、失焦释放。每台独立确认授权 | [同屏编码共享](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/src/server/video_service.rs#L1290-L1315)和[多用户帧率选择](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/src/server/video_qos.rs#L667-L684)可能拖慢普通交互。若影响正常会话，退回状态卡，另评估独立低清流 |
| 批量分发、协作 | 先固定目标、逐台授权、确认、取消、重试和结果。复用已授权文件通道。复杂群控单独设计 | 禁止选择范围因翻页或新增设备而扩大，失败按目标列出 |
| 临时邀请、可信配对、虚拟麦克风、图形 CLI、移动手势、鸿蒙、Agent / MCP | 保留为后续独立课题。优先投向能改善管理效率的项目 | CrossDesk 配对与 RustDesk 的信任登录含义不同。图形 CLI 与远程终端、虚拟麦克风与已有语音通话分开估算 |

### 1、统计计算规则

在线设备来自最近的有效注册状态及心跳新鲜度，受控设备按已授权桌面会话的目标设备去重，活动会话逐条计算并按类型细分。控制端日活建议用北京时间自然日，按有成功会话的控制端标识去重，另列登录账号数。重启后未确认的会话显示恢复中，日活缺失标记采集不完整。逻辑参考 [CrossDesk 指标口径](https://github.com/kunkundi/crossdesk-server/blob/f3bf658454440ee2f2831b4b2e7c50c4eee87790/docs/ADMIN.md#L95-L101)。

本地[连接清单](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/src/server/connection.rs#L7138-L7142)包含待授权连接，需要用[授权事件](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/src/server/connection.rs#L2021-L2044)、结束记录及心跳交叉核对。单机两个控制者同时访问时应显示 1 台受控设备、2 个活动会话。单纯心跳、登录或待许可不能计为成功。发出断开只标记处理中，收到结束证据后再改为已结束。

### 2、浏览器远控的两条路线

本地 `flutter/web/js/` 缺失，[Dart 桥](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/flutter/lib/web/bridge.dart#L139-L182)依赖独立 JS 运行时。管理网页可独立交付。先验证保留 Flutter 外观的 [rustdesk-web-core](https://github.com/quietlydismantled/rustdesk-web-core) 与 [temandroid](https://github.com/temandroid/rustdesk-web) 组合，再对照独立的 [rdweb](https://github.com/bropines/rdweb)。只选一条。前者[固定的客户端版本](https://github.com/temandroid/rustdesk-web/blob/18e048b783bc4d7fc4b3ec69c794c27d30f050f1/RUSTDESK_REF)与本地相隔 363 个提交，需核对 JS 桥、协议、中文字体、音频、输入和下载。后者是独立客户端，须评估重做 UI 的成本。未验证成功时明确保留「打开本机客户端」。

## 五、预期改动与上游维护

初期客户端零业务修改。服务端以选定上游为基线，按管理域、策略、信令接入点、控制台、测试和文档分开提交。保留来源和可追溯历史；先统计对上游的差异再选迁入方式。

| 未来改动处 | 为什么需要 | 回归范围 |
|---|---|---|
| 管理服务的用户、设备、通讯录、权限、策略、审计 | 修复兼容差异及补全 Pro 管理逻辑 | 客户端 API、管理脚本与控制台三方往返、存量数据 |
| 配套 `hbbs`，必要时 `hbbr` | 受管连接判定、角色传递、节点状态和 WebRTC | 同网、异网、中继、重连和换向；无新增能力时保留上游路径 |
| 现有控制台前端 | 按官方菜单、表格、交互实现视觉与流程对齐 | 多角色、语言、尺寸、加载/空/异常态 |
| 可选 `flutter/lib/desktop/`、`flutter/lib/models/` | 仅在正式进入 X03/X04 时增加临时预览与会话入口 | 关闭扩展时原有偏好、窗口、输入、声音和共享会话不变 |
| `libs/base`、`libs/hbb_common`、原生及网页桥 | 仅在实际协议缺口有证据时评估。客户端独有逻辑优先放前者，共享子模块单独审查 | 新旧端协商、可降级、原生与 Web 分别验证，禁止本地运行桥接生成器 |

[实施计划](../plans/2026-12-12-implementation.md) · [联调方案](2026-12-12-validation-design.md)
