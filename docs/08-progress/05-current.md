# LumaPierServer 主分支回归范围

> **状态** — CURRENT · beta.9 至 beta.10 的复验结果及后续主分支变化<br>
> **对应代码** — 前十一章自 `e75ae37cde3931dbb58de14ae6186db59fb00150` 至构建提交 `3cbd4b8fa6222be963d353bfe570d9ff63ff0cf2`。后续改动见第十二至十五章，路径均以服务端仓库根目录为准。<br>
> **维护提示** — 合入后复核文件范围，按同一提交的测试、镜像和恢复记录更新证据。另发版本时单独编写发行说明。<br>
> **最后验证** — 2026-12-29（v0.1.4 本地隔离验证及发布输入，历史验收按原日期）

## 一、如何判断是否需要复测

[beta.10](06-beta10.md) 包含前十一章记录的改动。[beta.9](04-beta9.md) 的下载包保留旧功能。此前的[验收记录](01-acceptance.md)和[回归清单](03-regression.md)保留原验证条件。第七至十一章分别记录各轮验证与尚未覆盖的环境。

- **已有部署**先记录数据库版本、二次验证策略、控制角色与个人限制。升级从 294 经 295 到 296。先备份并在隔离目录验证恢复，回退应使用匹配旧程序的升级前备份。
- **浏览器用户**分别检查管理台、网页远控、经典版和访客链接。页面能打开、账号能登录、能看见设备、被控端同意和收到首帧是不同的验收步骤。
- **打包与运维人员**核对同一提交的管理台、网页入口、内嵌脚本与配套信令。应用镜像、完整离线部署包和实际发布附件分别检查。

## 二、账号登录、删除和个人限制

### 1、登录与账号生命周期

| 既有文件 | 受影响的入口、改动及复核原因 |
| --- | --- |
| `crates/server/src/services/login_security.rs`、`web/src/pages/SystemSettingsPage.tsx` | 初始策略与缺省字段统一为管理员可选绑定验证器。核对空库可进入管理台、显式强制策略仍要求绑定、已绑定账号重新登录仍须验证。 |
| `web/src/i18n.ts`、`web/src/locales/ru.ts` | 管理员未绑定时说明可稍后启用。中文默认标题、欢迎语、版本标签和发件人占位符采用 LumaPier，避免品牌名重复或与中文粘连。 |
| `conf/admin/hello.html`、`crates/server/src/services/mail_templates.rs` | 更新默认欢迎内容与中文邀请邮件，让收件人能识别设置密码的站点。复核账号替换、口令流程与自定义模板。 |
| `crates/server/src/services/user.rs` | 删除账号的事务同时删除个人控制限制。失败回滚时须保留旧限制，删除成功后不能把上一个账号的限制留给相同编号。 |
| `crates/server/src/http/security.rs`、`crates/server/src/http/delegated_admin_tests.rs` | 测试分别核对默认登录与显式强制策略，以及删除成功和失败后的个人限制，防止只验证成功响应。 |
| `crates/server/src/http/console_audit.rs`、`crates/server/src/http/developer.rs` | 仅补齐测试库的控制限制表，使原有审计、开发者接口涉及的删号测试经过同一事务。 |

### 2、从保存到新连接授权

| 既有文件 | 受影响的入口、改动及复核原因 |
| --- | --- |
| `crates/entity/src/control_role.rs`、`crates/server/src/bootstrap.rs` | 在 `control_roles` 增加可空的 `extra_denies`，保留键鼠、剪贴板、文件三列。核对 294 旧记录迁移、扩展值写入和重启后再次读取。 |
| `crates/server/src/http/router.rs`、`crates/server/src/http/routing_policy.rs` | 新增管理员能力查询 `GET /api/admin/control-capabilities`，个人保存改由服务层校验。列表只表示后端识别的字段，不能证明终端已经执行。 |
| `crates/server/src/services/device_admission.rs` | 将 13 项限制编码为协议中的禁用位。旧请求仍须提交原三项布尔值，未提交的扩展项保持不变。拒绝未知字段、无效值或异常存储内容，避免误开放操作。 |
| `crates/server/src/services/pro_roles.rs` | 个人和命名角色写入支持 `expected_info` 校验，旧快照与现值不符时拒绝覆盖。新连接取个人与启用角色禁用项的并集。停用或删除角色后，个人限制继续生效。 |
| `crates/server/src/http/security/tests/pro_roles.rs` | 从真实路由验证能力、受限账号、旧版写入、过期快照和成员冲突。核对被拒请求不会留下部分分配。 |

新增十项涵盖远程打印、音频、摄像头、终端、TCP 隧道、重启、会话录制、屏蔽本地输入、远程修改设置和隐私模式。USB 没有对应的被控端实现。启用 `MUST_LOGIN=Y` 后，限制适用于经配套信令授权的新连接。客户端本地设置与被控端确认仍然生效。旧版 `hbbs` 遇到扩展禁用项可能拒绝整个连接。Android 被控端、旧客户端与 IP 直连不能按此推断限制生效。对已建立会话，仍应单独核对断开和审计结果。

## 三、管理台操作与显示

### 1、控制角色和个人权限

| 既有文件 | 受影响的入口、改动及复核原因 |
| --- | --- |
| `web/src/features/roles/model.ts`、`web/src/features/roles/RoleEditor.tsx` | 按服务端能力构造角色草稿与提交内容，编辑时保留原始快照。仅能力接口返回 HTTP 404 时切换至三项旧版模式。读取失败或结构异常时阻止危险写入。 |
| `web/src/features/roles/RolesPage.tsx`、`web/src/features/roles/RoleMembers.tsx` | 列表和成员窗口展示现有限制。改变状态或成员前重新读取角色，防止使用已过期的内容分配权限。复核同一账号重复添加、与其他角色冲突和撤销。 |
| `web/src/features/roles/RoleControls.tsx`、`web/src/features/roles/messages.ts` | 中英俄提示区分角色已更新、已有归属、能力不全与网络失败，使管理员能判断应刷新还是先解除旧分配。 |
| `web/src/pages/DeviceAdmissionPage.tsx`、`web/src/features/roles/ControlSummary.tsx` | 用户列表中的主控权限分别显示个人设置、继承来源、当前生效值和保存后预览。解除个人限制时核对角色仍禁止的操作。 |

新增 `web/src/features/roles/ControlFields.tsx`、`web/src/features/roles/controlApi.ts`、`web/src/features/roles/controlPolicy.ts` 集中处理控件、能力读取和字段校验。相邻的 `web/src/features/roles/controlApi.test.ts`、`web/src/features/roles/controlPolicy.test.tsx` 覆盖兼容与冲突。成员和启停操作的前端重读仍有并发窗口，不能替代服务端事务校验。

### 2、首次配置与日常操作

| 既有文件 | 受影响的入口、改动及复核原因 |
| --- | --- |
| `web/src/pages/LoginPage.tsx`、`web/src/components/AppShell.tsx`、`web/src/styles.css` | 登录与初始化共用品牌区。桌面使用本地灯塔插画，手机保留紧凑标识和表单。复核深浅色、导航收起、键盘焦点与连续打开弹窗时保存按钮是否可点。 |
| `web/src/pages/OverviewPage.tsx`、`web/src/components/WelcomeConfiguration.tsx`、`web/src/components/ActivityTrend.tsx` | 工作台先展示管理指标，按需打开接入配置。复核复制、二维码、下载状态、趋势切换和按日期跳转审计。 |
| `web/src/resource/ResourcePage.tsx`、`web/src/resource/registry.tsx`、`web/src/components/TableState.tsx` | 设备表窄屏改为带字段名的纵向布局，调整快捷操作、选中行、启停标记和空态。检查表格与状态墙切换、批量选择及长文本时固定栏是否遮挡按钮。 |
| `web/src/locales/backupAndGrants.ts`、`web/src/components/LumaPierViews.test.tsx` | 更新部署备份的中文品牌提示，验证默认标题替换并保留管理员自定义标题。备份命令和恢复条件不随文案变更。 |

## 四、网页远控与旧入口

### 1、首页、登录和会话交接

| 既有文件 | 受影响的入口、改动及复核原因 |
| --- | --- |
| `web/package.json`、`web/vite.config.ts` | 分别构建管理台与网页远控，后者放在 `resources/admin/connect/`。在编译 Rust 前检查两份入口及其静态资源，避免只更新其中一份。 |
| `crates/server/src/http/static_files.rs` | `/webclient/` 优先返回新入口，缺少新入口时回退到经典版。`/webclient/ui/` 仅提供相应静态资源，客户端网络无需开放管理台。`/webclient/viewer.html` 使用独立会话页并读取站点下发的公开配置。 |
| `resources/web/guest.html`、`resources/web/guest.css`、`resources/web/favicon.svg` | 普通会话与访客会话共用画布、工具栏和状态提示。检查两种入口的文案、深浅色、全屏退出和断开后返回链接，避免访客误用普通账号流程。 |
| `resources/web/js/src/guest.ts`、`resources/web/js/src/guest-viewer.ts` | 区分普通账号的一次性跳转和访客凭据。核对目标、账号归属和权限变化，区分离线、等待批准、仅查看及管理员断开。刷新会话页不得自行重连。 |

新增 `web/connect.html`、`web/src/connect/main.tsx`、`web/src/connect/client.ts`、`web/src/connect/messages.ts` 和 `web/src/connect/style.css`，分别提供入口、页面、客户端请求、三语提示和样式。网页远控使用同源客户端接口，登录状态与管理台分开。ID 链接可预填，用户确认后才发起连接。最近记录按账号保存在浏览器，设备目录按当前授权分页，撤权后要分别检查目录和再次连接。旧分享参数转交经典版。`web/src/assets/lighthouse.webp` 仅作本地配图。

### 2、消息处理与缓存

| 既有文件 | 受影响的入口、改动及复核原因 |
| --- | --- |
| `resources/web/js/src/connection.ts`、`resources/web/js/src/message.ts` | 为每次会话生成非零编号并在登录重试时复用，按协议编解码。去掉空闲轮询，处理不支持的权限通知后继续读取后续画面与关闭消息。桌面端校正 Shift 字母的按下和抬起，保留组合快捷键。 |
| `resources/web/js/src/globals.js`、`resources/web/js/src/ljw.js` | 普通会话页与访客页跳过经典版画布初始化、网址参数和默认配置读取路径，减少重复初始化及不必要的调试输出。复核经典版仍可单独打开。 |
| `resources/web/js/dist/index.js`、`resources/web/flutter_service_worker.js`、`resources/web/index.html` | 同步运行脚本、缓存修订值和经典版加载动画。既要检查全新浏览器，也要检查有旧缓存的浏览器能否取得新版脚本。 |
| `resources/web/VENDOR.md` | 记录新版、经典版与访客页各自的资源来源和复建方法，避免在嵌入目录安装开发依赖。 |

## 五、信令、备份回归与发布

### 1、镜像和配套信令

| 既有文件 | 受影响的入口、改动及复核原因 |
| --- | --- |
| `deploy/package.sh`、`deploy/.gitattributes`、`deploy/Dockerfile` | 从校验后的上游包提取 `hbbr` 和工具，另行编译 `hbbs`。补丁固定 LF，镜像标签记录路由授权源码摘要。复核最终二进制架构与标签，防止混入只识别三项的旧信令。 |
| `deploy/offline.sh` | 离线压缩包内生成的中文入口和手册统一品牌。抽查解压后的文档、源码和恢复说明链接。 |
| `.github/workflows/lumapier.yml` | Linux 在临时目录重建 Web Client v1，运行连接单测并逐文件比对已跟踪的 JavaScript，避免源码已改但服务端仍嵌入旧脚本。 |
| `.github/workflows/lumapier-images.yml` | 给原生架构构建留出信令编译时间。两份部署包通过各自检查后，再离线合并和回读应用镜像索引，单独保留归档和摘要。 |

新增 `deploy/signal/Dockerfile` 固定上游源码与子模块，应用 `deploy/signal/denials.patch` 后校验源码摘要并运行授权测试。信令只接受继承与禁用，不允许强制开启。新增 `tools/verify-index.py` 分别核对 amd64、arm64 子清单、镜像配置和层摘要。合并的 OCI 应用归档不含 PostgreSQL 或部署脚本，不能直接替代完整离线包。

### 2、隔离验证和备份恢复

| 既有文件 | 受影响的入口、改动及复核原因 |
| --- | --- |
| `tools/smoke_console.py` | 空库初始化先确认未绑定管理员可以进入设置，再按场景主动绑定并重新登录，避免自动绑定掩盖默认策略错误。 |
| `tools/smoke_roles.py`、`tools/smoke_operations.py` | 对照能力清单逐项核对授权位、个人与角色并集、停用、删除、旧请求和过期写入。兼容测试需确保旧编辑器没有清除扩展限制。 |
| `tools/console-smoke/run.mjs` | 浏览器覆盖首次跳过绑定、角色与个人限制预览及保存。新增 `tools/console-smoke/web-client.mjs` 检查预填、独立登录、设备授权撤回、移动深色模式和退出。该用例拦截 WebSocket，不会建立真实远控会话。 |
| `tools/verify-image.sh` | 增加配套信令摘要和三种网页入口检查，继续执行原有备份、恢复、失败和重试流程。最后另起空库运行短时连续回归，避免污染恢复前后的对照数据。 |

备份复测要核对互斥、归档摘要与大小，在独立空目录恢复后比较账号、设备、连接、文件和告警审计、策略回报及信令公钥。再模拟归档失败，核对上次成功记录仍在、失败可见、重试成功后失败提示清除。升级后的复测还要对照个人扩展限制和角色关联，不能仅凭备份摘要确认恢复成功。

新增 `tools/smoke_soak.py` 在一次性 PostgreSQL 实例上模拟设备心跳和连接上报，反复检查分页归属、策略回报、权限、活动连接和审计闭合。镜像流程配置的 36 秒检查只能发现短时数据漂移或服务重启，不能证明真实桌面连接质量或长期容量。

### 3、预发行规则

| 既有文件 | 受影响的入口、改动及复核原因 |
| --- | --- |
| `tools/github-release.py` | 按 beta 编号定位唯一的版本说明，保留 beta.9 的既有说明路径。核对构建任务编号、完成状态、提交和附件来源，拒绝错配的清单字段或归档。 |
| `.github/workflows/lumapier-release.yml` | 引入 `tools/test_github_release.py` 的离线规则测试。仅发布脚本变更且清单与版本说明未变时跳过候选预检，避免把历史发布当作新候选。 |

## 六、说明与入口同步

| 既有文件 | 受影响的读者及复查原因 |
| --- | --- |
| `README.md`、`README.zh-CN.md`、`docs/README.md`、`docs/00-doc-rules.md` | 统一 LumaPier 品牌和文档入口，区分主分支操作说明与已发布附件。 |
| `docs/01-overview/01-architecture.md`、`docs/04-modules/01-console.md`、`docs/07-inspired/projects/crossdesk.md` | 核对系统组成、登录策略与借鉴范围，避免把参考项目能力写成已完成的端到端验证。 |
| `docs/02-getting-started/01-deploy.md`、`docs/02-getting-started/02-offline.md`、`docs/03-config/01-network.md`、`docs/03-config/02-proxy.md` | 区分源码部署、离线包和代理入口。浏览器本地覆盖在经典版验证，新版网页连接取部署配置。 |
| `docs/10-developer-api/01-contract.md`、`docs/assets/control-roles.png` | 对照能力接口、个人限制与启用角色合并规则更新接口说明和角色截图，防止沿用三项旧界面判断可配置范围。 |
| `docs/assets/README.md` | 登记新版角色编辑器及新增的管理台登录截图 `docs/assets/console-login.png`、网页远控桌面截图 `docs/assets/web-client.jpg` 与手机截图 `docs/assets/web-client-mobile.jpg`，区分两个登录入口。 |
| `docs/06-build/01-build.md`、`docs/08-progress/01-acceptance.md` | 记录双架构制品、信令来源和验收边界，保留旧版会话证据对应的版本。 |
| `docs/developer-access.zh-CN.md`、`docs/local-maintenance.zh-CN.md`、`docs/notification-routing.zh-CN.md`、`docs/security-upgrade.zh-CN.md`、`docs/self-signed-client.zh-CN.md` | 中文对照资料沿用原路径，核对品牌和引用，保留历史来源及管理台内嵌帮助入口。 |

## 七、本轮证据与未覆盖项

| 已完成的验证 | 证据适用范围 |
| --- | --- |
| Windows 工作区 `cargo test --workspace --locked --offline` | 10 套，424 项通过，0 项失败，3 项忽略。忽略项未计入通过数量。 |
| 管理台 `pnpm --dir web test` | 27 套共 87 项通过。另在隔离 Edge 中用合成数据核对中英俄、明暗主题、320 像素窄屏和桌面布局。 |
| PostgreSQL 17.10 空库浏览器联调 | 在管理台逐项选择 13 项限制，保存、重新打开和撤销均通过。该结果只证明管理流程和读写一致性。 |
| 连接脚本、信令与发布规则 | `resources/web/js/connection.test.cjs` 的 3 项 Node 测试通过，覆盖 Shift 字母、未识别权限通知与会话编号。信令授权测试 2 项、发布规则离线测试 3 项通过。 |

[代理检查脚本](../../tools/verify-proxy.py)分别核对新版首页、会话页和经典版的实际资源路径。离线代理手册仅链接随包交付的本地文件，避免离线安装时出现失效链接。

独立 Nginx 代理实测通过 HTTPS 与两条 WSS 升级。新版会话页在隔离 Linux 桌面上经人工批准，随后浏览器解码 1440 × 900 画面。断开后可见最近连接并能正常注销。

[双架构离线复验](https://github.com/xjfyt/LumaPierServer/actions/runs/50004814747)中，amd64 完成离线安装与恢复。arm64 构建完成，PostgreSQL 已就绪，应用容器在探针执行前反复重启。 `deploy/health.sh` 区分 API 和信令端口的探针失败。 `deploy/package.sh` 在最终镜像内检查三个服务进程的版本命令。 `deploy/start.sh` 记录退出的进程和状态码，`tools/verify-image.sh` 在清理临时容器前只保留启动诊断。

[镜像内启动检查](https://github.com/xjfyt/LumaPierServer/actions/runs/50007470647)发现 arm64 的 `hbbs` 缺少 `libssl.so.3`。 `deploy/Dockerfile` 在运行镜像中安装 `libssl3`，已有启动检查继续用于两种架构。

本轮还在独立 PostgreSQL 实例完成了新版网页登录、已分配设备、窄屏深色视图、撤权刷新与退出测试。使用含两个合成用户与一个控制角色的 294 备份，先恢复至空目录再升级到 295。再次备份并在另一空目录恢复，核对 55 张表、用户、角色、设备、会话审计的数量与信令公钥一致。

以下项目需用本次最终提交和对应运行环境另行验收。

1. 在配套信令与受支持的被控端上核对新入口的登录、批准、首帧、输入、授权限制、撤权与断开。单测和经典版历史记录不覆盖本次新入口的真实连接。
2. 在隔离 PostgreSQL 实例中重做 294 到 295 的升级、备份失败重试和空目录恢复对账，保留升级前后的限制与审计结果。
3. 核对最终提交的持续集成、双架构镜像、离线部署包、OCI 索引和候选发布预检。尚无结果的任务不计为通过，本页不代表已生成新发行版。

## 八、2026-12-19 连接质量和运维

按[实施计划](../09-archive/plans/2026-12-19-session-quality.md)执行。以下记录单独对应本轮工作区，未向现有部署发布。

| 模块 | 实现与验证 |
|---|---|
| 管理库和心跳 | 296 在 295 上增添可空连接标识和四个索引。临时 PostgreSQL 17.12 空库回退到等价 295 表结构后重启升级，核对已有设备和索引。对同一组三个活跃编号并发重复上报 36 次，行号、首次时间和序列值不变，增减与省略列表均符合预期 |
| 审计和策略 | 合成同号重连、迟到关闭、同会话号不同连接实例、回执跨批清理。自适应码率按托管记录回收。额外验证见[模块说明](../04-modules/01-console.md)和[接口约定](../10-developer-api/01-contract.md) |
| 设备与中继 | 列表按同一服务端时间筛选，跨页关注保留设备组限制，详情快捷筛选与导出复用精确条件。Chromium 用两个合成账号、13 台设备复核跨页关注、账号隔离、时钟偏差和详情失败重试。中英俄界面在 320、390、640、768 像素宽度下均未横向溢出。中继配置分开显示保存和下发，未做生产节点故障演练 |
| 网页会话 | 8 项通信测试通过。在 Chromium 用合成 VP9 和模拟信令验证普通、访客入口，覆盖解码器延迟 3 秒、快速切屏、6 秒无确认恢复和关闭。两个入口的 index.js 均核对原始与 gzip 解压数据相同、ETag 分离与 304 |
| 工作区 | Windows 上 Rust 440 项通过、3 项忽略。管理台 30 套 95 项通过，完成类型检查与两套 Vite 构建。另在一次性 PostgreSQL 空库执行带原版脚本的 `tools/smoke_console.py`，覆盖 9 个脚本中的 64 种操作。跳过需要隔离收件器的邮件邀请，未启用外部通知 |

没有测量生产负载、真实跨网首帧、多人观看时延和完整原生端的媒体性能。合成样本不能替代目标部署的升级备份与隔离恢复演练。

## 九、2026-12-19 管理台巡检与界面

按[实施计划](../09-archive/plans/2026-12-19-operations-console.md)在主分支完成。操作见[管理台指南](../04-modules/01-console.md)，字段与兼容约定见[接口说明](../10-developer-api/01-contract.md)。本轮不改变客户端协议，不新增数据库迁移。管理台与服务端应一起构建和回退。巡检功能已包含在 [beta.10](06-beta10.md) 中。

### 1、变更与复核范围

| 路径 | 变化及复核重点 |
| --- | --- |
| `http/admin.rs`、`http/api.rs`、`services/peer.rs`、`services/group.rs` | 设备清单按授权、心跳与归属取交集并回显巡检项。组名按字面搜索，按需一次聚合当页设备组。旧调用不请求分组统计。检查空组、跨组、时间边界和关注清单 |
| `services/overview.rs`、`services/overview/activity.rs`、`services/login_log.rs` | 全站总览限完整管理员。平台与六类设备数量一起汇总，7 或 30 个自然日对齐审计时区，删除的登录记录不再计入。核对夏令时、零值和失败重试 |
| `services/audit.rs`、`services/audit_devices.rs` | 最近连接与审计列表共用时长与结束状态，批量查当前设备资料，排除个人通讯录备注。检查名称缺失、同号重连及精确跳转 |
| `http/security.rs`、`http/security/tests/{overview,pro_groups}.rs`、`http/console_audit.rs` | 补接口请求与统计对账。仅在测试中对 Windows 清理临时 SQLite 文件遇到的共享冲突短暂重试，其他错误仍直接失败 |
| `AppShell`、`ConsoleSearch`、`AuthenticatedApp`、`MessageCenterPage`、`unreadMessages`、`styles.css` | 按可见菜单搜索、重复打开同一设备或关注墙、同步未读数。保留角色首页，诊断、中继、管理员审计清理和录屏存储面板按需加载 |
| `qrCode.ts`、`WelcomeConfiguration`、`EnrollmentPanel`、`EnrollTotpPage`、`MyProfilePage`、`WebClientSettingsPage` | 生成二维码时才加载本地编码库，保留各自尺寸与失败回退。浏览器仅能访问本地测试站点时，客户端接入二维码仍可正确显示 |
| `OverviewPage`、`FleetOverview`、`ActivityTrend`、`activitySeries`、`dateFormat` | 区分空库与日常总览，显示最近事件、7 或 30 天趋势、日均与峰值。核对时区、键盘、按日跳转、汇总导出和日期缺口。无时区的 UTC 时间按同一瞬间显示 |
| `ResourcePage`、`registry`、`linkedFilters`、`AuditControls`、`GroupMoveControls`、`DeviceGroupPresence` | 组名检索、在线率与清单跳转。旧服务未回显巡检条件时不展示未筛选的设备供操作。切换视图时清空批量勾选 |
| `DeviceStatusWall`、`FleetViews`、`fleetViews`、`i18n.ts` 与 `locales/` | 墙内按页筛选、复制编号、常用视图、三语文本与窄屏布局。检查浏览器存储异常、账号和角色隔离、失效条件及无结果恢复 |

### 2、验收记录

- Windows 完成冻结锁文件安装、管理台 36 套 116 项测试、类型检查、管理台与网页入口构建。另以美西时区复测 116 项。Rust 工作区 444 项通过，3 项因 MariaDB、OpenLDAP 与带摘要的 Windows 实包环境缺失按标记忽略。控制台开发构建通过。
- 两个独立的 PostgreSQL 17.12 空库分别运行 `tools/smoke_console.py` 和 `tools/console-smoke/run.mjs`。9 个原版脚本的 65 项操作验证 64 项。核对总览权限、组计数、首次心跳、日期与导出、重复快捷导航、常用视图恢复、批量移组、角色和撤权。没有接入隔离 SMTP，跳过邮件邀请，未启用外部投递或备份专项。
- Chromium 检查总览、设备组、设备墙和列表，宽度 320、360、390、640、768、1024、1080、1280、1440，中文、英文、俄文和深浅两种主题共 216 种组合，未发现整页横向溢出。另核对普通成员、审计员、设备组操作员与完整管理员的快捷入口。未测试手机真机。界面示例使用[合成数据](../assets/README.md)。
- 同一浏览器切换两位合成管理员，验证视图不会串号、恢复视图清空批量勾选、重登后可恢复和删除。模拟 30 天请求只返回 7 天或返回重复日，确认导出受限、重试后可按峰值日期跳至审计。自动刷新只请求总览，失败后保留上一次结果。
- 在相同功能的构建中对比按需加载前后，从全新浏览器登录到已有设备的总览，两个脚本的压缩响应体合计由 547,729 降为 526,204 字节，减少约 3.9%。检查四个延迟加载的页面和客户端接入后，所需脚本均可加载。入口及登录后脚本压缩传输前仍超过 Vite 的 500 kB 分块提示线。此数值只衡量首段下载量，不能推断设备端的远控延迟。

### 3、合成数据查询基线

临时 PostgreSQL 17.12 与 Windows 开发构建同机运行，使用 150 个设备组、15,000 台设备和 30 天共 90,000 行桌面审计。数据库执行 `ANALYZE` 后复用同一回环 HTTP 会话，每种请求预热 2 次，再交替串行采样 10 次。计时含 JSON 解析。分页取第 2 页，每页 25 条。

| 请求 | 中位耗时（毫秒） | 最大耗时（毫秒） |
| --- | ---: | ---: |
| 7 天总览 | 41.13 | 48.92 |
| 30 天总览 | 133.35 | 144.32 |
| 设备组列表 | 3.86 | 4.77 |
| 设备组列表附带统计 | 6.40 | 8.78 |
| 离线超过 7 天 | 5.51 | 7.09 |
| 已离线 | 6.73 | 8.83 |

含预热共 72 次响应对账通过。6,000 台在线、7,500 台离线、1,500 台未上报。2,250 台长期离线属于离线数，750 台禁用与上述分类可重叠。7 天和 30 天桌面会话合计分别为 21,000 和 90,000。没有旧版本同条件对照、并发压测或生产环境数据。

## 十、网页会话、品牌与小主机部署

- [网页连接入口](../../web/src/connect/main.tsx)在登录和二次验证后保留待确认的目标，提供账号校验、目录加载重试与按账号清空最近记录。手动确认与远端批准分别保留。
- [网页解码和回退](../../resources/web/VENDOR.md)同时服务普通和访客会话。WebCodecs 按输出绘制，OGV 按需加载。中断、切屏时使旧解码结果失效。经典版保留原解码器。[TailRemote 对照](../07-inspired/projects/tailremote.md)记录适用范围与复验方法。
- 管理台默认显示 LumaPierServer，原有自定义标题和图标保留。同步默认欢迎文字、事务邮件、命令帮助、镜像来源与 API 文档。发布包前缀、容器名、监控指标键、数据路径和已绑定验证器兼容旧版。客户端展示名为 LumaPier。
- [部署模板](../../deploy/compose.yaml)支持分别设置应用与数据库的 CPU 和内存上限。准备脚本下调超出本机核数的默认值，已有站点按[升级步骤](../05-maintenance/01-recovery.md)处理。初始化、备份和自签客户端设置共用新目录创建逻辑，保留原有 Unix 权限。
- 本机生产网页构建通过，前端 124 项、Rust 445 项通过，Rust 另有 3 项按环境跳过。隔离 PostgreSQL 17.12 验证 9 份兼容脚本中的 64/65 项，余下的 SMTP 邀请由镜像任务覆盖。管理台 Chromium、登录转网页和会话撤销流程通过。另检验 108 组管理台布局及 108 组模拟网页入口布局。屏幕测试使用本机合成画面，没有连接用户设备。

## 十一、2026-12-20 网页资源、操作体验和首次接入

### 1、网页回退资源

[打包脚本](../../crates/server/build.rs)为普通及 SIMD 两种 VP9 回退模块、解码脚本与 Worker 生成 gzip 版本。管理台、网页入口和访客端的静态响应复用原有字节，避免每个请求都复制一份资源。HTML 改写和动态配置仍按各自的路由处理。

[路由回归](../../crates/server/src/http/static_files.rs)核对静态借用与动态所有权转交、原始内容与解压内容一致、WASM 类型、缓存变体以及条件请求。14 项静态资源测试均通过。体积数据见 [TailRemote 对照](../07-inspired/projects/tailremote.md)。

### 2、网页输入和撤权

[远程画布](../../resources/web/js/src/guest-viewer.ts)按物理键匹配按下与抬起。失焦、切屏与主动断开时释放已按下的键和拖动按钮。远端撤回权限时只清除本地按键、指针、待发送移动与输入法草稿。触屏支持空输入框退格，禁用剪贴板后不接受粘贴。两个入口的缓存同时升到 `lumapier-0.1.0-6`。

Node.js 24 的 17 项测试通过。[Chromium 复验](../../tools/console-smoke/viewer-vp9.mjs)通过 14 组，普通账号和访客入口各覆盖两条 VP9 解码路径的桌面与触屏视口，另测 6 组解码故障和回退。预载上一版缓存后两入口均获取新脚本。Windows 复跑工作区 446 项通过，3 项依赖外部环境而跳过。管理台 124 项通过，隔离 PostgreSQL 17.12 与 Chromium 完成首次设置、权限、巡检和网页入口流程，兼容脚本本地覆盖 64/65 项。邮件邀请留给完整镜像测试。

### 3、首位管理员与客户端检测

[首位管理员](../../crates/server/src/bootstrap.rs)与网页向导、登录共用账号格式。隔离 PostgreSQL 17.12 首启写入一次性凭据，移除环境变量并重启后仍可用大小写混合的账号登录，原有强制改密标记保留。未改已有管理员。[客户端检测](../10-developer-api/01-contract.md)只返回服务和数据库状态，15 个并发工作线程共发起 60 次请求，未收到额外字段。旧运维路径按[反向代理指南](../03-config/02-proxy.md)保留在本机。

本机最终生产构建、管理台 124 项、Rust 工作区 450 项通过，另有 3 项按环境跳过。隔离 PostgreSQL 17.12 的 64 项兼容操作和管理台浏览器复测通过。同一提交的 Linux 工作区 453 项通过，3 项跳过。amd64 与 arm64 离线镜像都完成了 9 个脚本的 65/65 项操作、精简健康响应检查，以及账号、设备、公钥与审计恢复对账。见[Windows 与 Linux 检查](https://github.com/xjfyt/LumaPierServer/actions/runs/50510530776)和[双架构镜像及备份恢复](https://github.com/xjfyt/LumaPierServer/actions/runs/50510530948)。独立 OCI 应用归档保留在构建附件，公开发行按 CPU 架构提供完整离线包。

## 十二、2026-12-21 至 26 日网页输入、账号与桌面会话

### 1、普通与访客会话

[远程画布](../../resources/web/js/src/guest-viewer.ts)新增「本机输入法」，默认保持按键转发。桌面浏览器可在本机切换输入法并选词，确认后发送文字。切换输入模式、失焦、撤权或切屏时清除未发送的草稿。普通和访客入口共用的脚本与样式缓存版本升至 `lumapier-0.1.0-7`。升级后按[网页资源复验步骤](../../resources/web/VENDOR.md)检查旧缓存、全新浏览器和触屏输入。

### 2、网页授权与企业身份源

[网页授权](../../crates/server/src/http/oauth.rs)在浏览器确认和客户端领取结果时分别校验会话，区分等待、已过期和需要额外验证。旧账号缺少管理员标记时向原生端返回布尔值。[企业登录](../../crates/server/src/services/oauth.rs)兼容需要 Basic 认证的身份源以及未声明 UserInfo 端点的 OIDC 提供商，部署方还可显式启用要求 S256 的公开客户端。操作步骤和限制见[配置指南](../03-config/03-sign-in.md)。

本章记录代码变化。真实双机输入法、目标身份源账号授权和升级后回归需按[验收清单](01-acceptance.md)另行留证，前述 beta.10 测试与镜像结果不覆盖本章。

### 3、设备中心和账号交接

本节为 beta.11 之后的源码变化。升级到管理库 297 前，先按[恢复说明](../05-maintenance/01-recovery.md)在副本演练。新版控制台沿用站点自定义图标，默认使用光翼。管理员进入设备管理，普通用户进入个人设备，受限角色保持原权限。旧版地址簿接口仍供兼容，网页管理入口已撤下。

| 使用方 | 复验要点 |
| --- | --- |
| 原生客户端 | [设备目录](../../crates/server/src/http/api/device_directory.rs)支持 `/api/peers?scope=owned` 和 `scope=accessible`。每页至多 100 条。本人范围只认当前用户归属，授权范围另算显式授权。管理员也不能把全站设备当成本人设备。 |
| 个人设备 | 核对[个人偏好](../04-modules/02-device-preferences.md)的别名、收藏、版本冲突、旧数据预览、重复导入和跨账号隔离。旧地址簿兼容期间仍需核对历史别名。 |
| 控制台和网页 | [网页交接](../../web/src/connect/handoff.ts)只传递短期操作意图。单击后 30 秒内，同站网页端已登录同一账号、本人设备在线且行号吻合才自动打开查看器。交接读取后清除，首次登录、换号、超时和旧版本需分别测试。 |
| Windows | [客户端入口](../../web/src/lib/rustdeskLinks.ts)要求 HTTPS 和本人设备。新版接收端会确认目标和重新查询归属，链接中不带密码或登录令牌。设备端授权仍独立执行。 |
| Agent | 使用[只读 CLI 与 MCP](../../tools/device-agent/README.md)和 `devices:read` 验证检索、同名消歧、状态与连接预检。预检不授予会话权限。 |

在不同空库依次运行常规控制台联调与[设备专项联调](../../tools/smoke_device_directory.py)。两者都创建临时数据，只可在隔离测试环境使用。站点、模拟数据、真实被控端画面和跨平台构建需分开验收。

### 4、本地验收

- `cargo test --workspace --locked --offline --no-fail-fast` 通过 471 项，忽略 3 项。其中混合目录用 630 台测试设备核对授权过滤、分页、个人偏好隔离与末页。前端通过 189 项测试，管理台与网页入口均构建成功，管理台有大于 500 kB 的代码块提示。
- 在隔离 PostgreSQL 17.12 的不同空库执行常规接口、设备目录和 Chromium 控制台验收。常规脚本覆盖 64/65 项，缺少隔离收件器的邮件邀请未执行。设备专项使用受限登记、虚构账号和设备，覆盖授权撤销、交接身份、偏好版本冲突和旧数据重复导入。
- 将专项数据库转储并恢复到另一空库，57 张表、62 行和 42 条序列核对一致。两条偏好、两条迁移记录、撤销后零条组授权与测试预期相符。仅为隔离空库样本，生产规模、历史脏数据和升级前回滚需另行验证。
- 只读 CLI 和 MCP 本地测试 7 项通过，未授权或启动任何设备控制。网页查看器使用模拟会话完成交接、视频及输入回归。尚未实测生产站点、真实身份源与跨机远控。

### 5、管理工作台与登录设备

完整管理员默认进入[工作台](../../web/src/pages/ManagementHub.tsx)，普通和受限账号保留各自入口。工作台突出账号、设备准入、活跃连接和审计。「待审批设备」跳转后由服务端在计数及分页前过滤。设备清单按当前页批量获取属主，完整管理员可从账号筛选其设备。跨页批量操作仍执行原授权检查。

[登录设备](../03-config/03-sign-in.md)只展示本账号有效的桌面会话。退出其他登录后该令牌不可继续使用，不会删除设备，既有 hbbs 连接按原规则处理。桌面链接只交接设备选择。网页新增独立观看模式，只有观看标识和交接数据吻合才加载，普通连接继续沿用原有流程。

本轮在网页制品重建后复跑 Rust 工作区，478 项通过，忽略 3 项。前端 219 项、查看器 22 项和 Chromium 16 组模拟视频回归通过。隔离库对账 57 表、66 行、42 条序列一致，未验证生产站点、真实跨机画面、邮件邀请和归档服务。

### 6、桌面登记和实时协助

[桌面版登录](../03-config/03-sign-in.md)后另行登记，按账号和安装标识领取设备 ID。支持同账号设备目录与经被控端许可的观看或控制，跨账号通过 ID 邀请。单个 API 进程维护在线状态与授权，管理员的旧设备清单和 hbbs 授权范围保持不变。

桌面版 v0.1.2 双方协商 v2 后可调节传输分辨率、画质和帧率上限。同账号设备可在同一私有 IPv4 子网建立加密 QUIC 直连，无法直连时使用 WSS 中转。与 v0.1.1 混用时保留基本中转。Windows 和 macOS 通过系统凭据库恢复有效登录。

桌面专用会话沿用管理库 298。完整且可续期的原生登录可在启用「保持登录」时兑换。核对原令牌失效、30 天有效期与按活动续期、撤销后断开、管理台隔离、受浏览器时限约束的授权不能续期和旧服务端兼容。Mac 端另验屏幕共享和键鼠控制分别授权及升级后重查。

[桌面工具](../10-developer-api/01-contract.md)在双方空闲时申请应用目录，在同账号控制会话收到首帧后才请求启动。核对站点、账号、请求设备之间的权限隔离，确认撤销后旧快捷项不能启动。另验旧客户端和观看模式的能力限制、文件偏移及摘要、目标端拒绝和超时。管理台[页面过渡](../04-modules/01-console.md)需比较鼠标、键盘、减少动态效果及自动刷新。

开发中的[区域帧扩展](../10-developer-api/01-contract.md)只在双方协商成功后启用。对照完整 JPEG 与已确认底图上的矩形更新，检查角色、确认频率、底图切换时丢弃过期矩形、同账号和跨账号观看权限，以及任一端未声明能力时回退。2026-12-22 在 Windows 执行 `cargo test --workspace --locked --offline` 通过 509 项，另有 3 项需要单独的 Windows 安装包、MariaDB 或 OpenLDAP 环境。管理台 243 项测试和构建通过。使用独立 PostgreSQL 17.12 空库在本机回环运行 `tools/smoke_desktop.py`，两轮通过，覆盖区域帧协商、确认方向、丢弃过期编号及新旧客户端兼容。测试仅传输合成数据。实际带宽、输入延迟和直连比例需要另行实测。尚未部署或发布此扩展。

在区域帧能力上追加多区域拼图、垂直滚动复用和手动带宽协商。双方均支持时检查分散矩形的来源和目标边界、累计面积、底图切换以及 1 至 100 Mbps 的手动配置。混用客户端时，核对无拼图消息透出且自动带宽保持原配置格式。2026-12-22 追加后复跑工作区测试，通过 513 项、忽略 3 项。在新建的独立 PostgreSQL 17.12 空库上运行 `tools/smoke_desktop.py`，拼图协商、手动带宽转发、已确认拼图接收、垂直滚动后覆盖单块新画面与过期更新丢弃均通过。该验证未连接真实设备。

**桌面路径和接收反馈（本地开发）**　为同账号的两端新增可选 Tailscale 候选协商，保留局域网路径和 WSS 回退。另按双方声明的能力转发有界接收报告，供被控端了解主控接收速率和解码负载。两项[扩展协议](../10-developer-api/01-contract.md)均在接受邀请后生效，使用旧版时继续原有路径。

2026-12-22 在 Windows 运行 `cargo test --workspace --locked --offline` 通过 517 项，另有 Windows 发行附件、MariaDB 和 OpenLDAP 环境依赖测试各 1 项未运行。`cargo build --offline --locked`、管理台 243 项测试和构建通过。独立 PostgreSQL 17.12 空库运行 `tools/smoke_desktop.py`，核验混合候选、保留地址拒绝、反馈方向及跨账号和旧端隔离。联调只交换合成消息，不接触真实设备。实际 Tailscale 路由、物理直连比例、视频吞吐和端到端延迟尚待跨机测量。未部署或发布。

升级需先核对[管理库 298](../05-maintenance/01-recovery.md)和[代理入口](../03-config/02-proxy.md)。已在 Windows 回环环境用合成后端检查 Nginx 样例的新旧路由。另见[独立业务联调步骤](../10-developer-api/01-contract.md)。实际跨机控制、站点升级与正式发布分别验收。

### 7、2026-12-26 桌面中转的预测帧排队

**问题**　两台 Windows 电脑以 1080p 快速滚动时，曾在两批连续预测帧中分别少收 2 帧和 5 帧。[双向收发](../10-developer-api/01-contract.md)使用独立的读写任务。网络积压的一批画面如果能在一次轮询中全部读取，被控端接收循环可能在主控端发送任务运行前占满四个位置，之后仍会转发依赖缺失图像的预测帧。

**改动**　[会话队列](../../crates/server/src/http/desktop_live/hub.rs)在最后一个位置被预测帧占用时，给[接收任务](../../crates/server/src/http/desktop_live/transport.rs)返回一次出队通知。任务释放锁后才等候，超时设置为 2 毫秒。已满或达到字节上限的队列仍丢弃超限预测帧。会话结束、覆盖积压画面或主控停用视频会使旧通知失效。保持原有的认证、输入、方向限制、协议字段和队列上限。

**可重复验证**　从仓库根目录运行 `cargo test --locked -p rustdesk-console --bin rustdesk-console desktop_live -- --nocapture`。[传输回归](../../crates/server/src/http/desktop_live/transport_io_tests.rs)在两个服务端任务之间传递按实测大小构造的合成消息。6 帧共 142842 字节，9 帧共 140958 字节。仅重用消息大小，不包含真实画面。单批送达且接收任务可运行时，改前两组只转出前 4 帧，改后均按序到达。持续阻塞下行时仍只保留 4 帧。分批每次最多传入 4 帧时前后都能按序到达。[队列回归](../../crates/server/src/http/desktop_live/avc_tests.rs)另覆盖超时后不重复等待、出队、停用、撤销和授权过期。

**范围**　Windows 下 `pnpm --dir web install --frozen-lockfile`、管理台测试 243 项和前端构建通过。`cargo build --locked --offline -p rustdesk-console --bin rustdesk-console` 通过。`cargo test --workspace --locked --offline` 通过 527 项，包括桌面实时通道 43 项。未运行的三项各依赖已验收的 Windows 发行附件、MariaDB、OpenLDAP。该轮为本地开发验证，未变更生产站点。

**双机验证**　在同一对 Windows 电脑上，给独立站点的被控端上行安排 3 次、9 次短时积压，再将积压的字节按序一次写出。两组均使用相同的内存解码主控。旧站点的 3543 个编码结果中有 59 张预测帧未在主控收到，其中 51 张之后紧接着另一张依赖帧。新版站点配合新版被控端，3687 张中少 2 张，之后都直接接独立关键帧。主控在解码之前仍会发生队列溢出，12 个突发都需要修复。两次测量的编码器状态和系统负载不同，比较服务本身的结果以固定消息试验为准。

另测两次 1.2 Mbps、一次 3.5 Mbps 的下行限速，不限速中转、自动直连和带短时排队余量的主控。连同前两场新版站点的测试共四次连接，20731 个编码结果在主控匹配到 20721 个。缺少的 10 个预测帧均紧挨独立关键帧。对应关系按每次连接的帧类型、字节数和先后顺序检查，最早与最晚可行匹配一致。记录在被控编码后与主控解码前取得，不能仅凭这两端的记录确认中间哪一层丢弃。

### 8、v0.1.3 正式版与遗留问题

运行源码和随包手册固定在 [`bcdb4c0982ce`](https://github.com/xjfyt/LumaPierServer/commit/bcdb4c0982ceb0b87c42392ec568aa859397a2a5)。见[版本说明](08-release-013.md)和[构建、升级演练与附件校验方式](../06-build/01-build.md)。需要在实际站点继续核查的范围如下。

| 范围 | 限制与核对方式 |
| --- | --- |
| 中转突发与低带宽 | 可写下行短时成批抵达时，出队通知能减少队尾丢帧。持续阻塞或超过字节上限仍会丢弃预测帧。比较整秒画面量的同时，记录最长停顿与恢复关键帧的在途时间 |
| 站点进程与代理 | WSS 在线状态不跨进程同步，连接期间应维持同一 API 进程。按[代理说明](../03-config/02-proxy.md)核对能力头和升级请求，断线后复查授权、窗口状态与重连 |
| 升级耗时 | 临时 PostgreSQL 小库无法预测现场索引耗时。升级前单独测量 `login_logs` 建索引和恢复时长，保留旧镜像与升级前备份 |
| 端侧覆盖 | 协议脚本中的图像、按键和电源指令为合成消息。真实跨机性能和权限差异按[桌面问题记录](https://github.com/xjfyt/LumaPier/blob/204491bd97eea27b88f3acf38f017d10df231198/docs/08-progress/09-known-issues.md)分别核对 |

### 9、v0.1.3 正式版发布核对

[发行标签 v0.1.3](https://github.com/xjfyt/LumaPierServer/releases/tag/v0.1.3) 对应 [`40bffbf1c83f06cfd4d115849171d5a9972f60af`](https://github.com/xjfyt/LumaPierServer/commit/40bffbf1c83f06cfd4d115849171d5a9972f60af)。这个提交包含发布清单、验证工具和版本说明。包内 `REVISION`、应用镜像标签与运行时健康检查使用镜像构建提交 [`bcdb4c0982ceb0b87c42392ec568aa859397a2a5`](https://github.com/xjfyt/LumaPierServer/commit/bcdb4c0982ceb0b87c42392ec568aa859397a2a5)。

| 核对项 | 结果 |
| --- | --- |
| [构建提交的工作区测试](https://github.com/xjfyt/LumaPierServer/actions/runs/51950425642) | Windows、Linux 各通过管理台 243 项，Rust 分别通过 527 和 530 项。各有 3 项依赖独立环境，未计作通过。Linux 另在一次性 PostgreSQL 实例运行接口联调 |
| [两种架构的镜像与恢复](https://github.com/xjfyt/LumaPierServer/actions/runs/51950425578) | amd64 和 arm64 都通过原生部署与备份恢复。另验证多架构 OCI 索引。该索引只作为构建制品保留，不用于完整部署 |
| [发行提交工作区检查](https://github.com/xjfyt/LumaPierServer/actions/runs/51952958871)和[主分支预检](https://github.com/xjfyt/LumaPierServer/actions/runs/51952958799) | Windows 和 Linux 工作区检查通过。主分支在 Linux amd64 上使用离线包中的服务程序和 PostgreSQL 17.10，分别对两个独立恢复副本执行下述迁移 |
| [标签发布](https://github.com/xjfyt/LumaPierServer/actions/runs/51953804312) | 再次核对来源、归档和草稿。从公开发行页下载两份离线包、两份单包摘要、版本说明、构建信息和总清单共 7 个附件，复核文件名、大小、摘要、内层镜像、平台与提交 |

1. 用已发布的 beta.11 离线包初始化管理库 296，登记合成账号和设备并登录。对恢复副本启动新版，核对 297 和 298 各有一条版本记录。重启后设备归属和登录记录未变，未自动建立设备偏好或桌面实例。
2. 用最后一个管理库 297 版本创建 3 个用户、2 台已归属设备和 2 条不同版本的偏好。恢复再升级，对比原有记录并核对外键、唯一索引、登录索引以及再次启动的结果。
3. 在独立空库完成桌面协议联调，另行备份和恢复 4 个桌面安装实例。重启后比较按行号排序的全部登记和偏好记录的摘要。演练使用合成数据，没有连接生产数据库、升级在用站点或测量现场停机时长。

## 十三、2026-12-29 本地移动观看和管理台变更

### 1、用户可见变化

移动端使用独立观看身份。仅可向同账号、支持 v2 的 Windows 主机请求观看。手机不出现在桌面设备目录中，已登录的桌面可从登录设备列表撤销它。原有客户端不会因站点升级自动获得移动观看能力。详见[登录与会话约定](../10-developer-api/01-contract.md)。

管理台总览将当前进程的桌面实时数据与旧设备统计分开，保留原有管理员权限。移动设备卡和抽屉优先展示常用操作，未选择设备时收起批量工具。登录和网页连接入口沿用原有登录、授权与会话协议。

### 2、测试范围

- 执行 `pnpm --dir web test` 与 `pnpm --dir web build`，250 项测试和两套前端构建通过。隔离浏览器用模拟数据核对中、英、俄三语，设备表格和卡片覆盖 320 至 1440 像素宽度。
- `cargo test --workspace --locked` 共 534 项通过。另有三项依赖指定 Windows 分发包、MariaDB 和 OpenLDAP 的测试按原约定忽略。
- 通过 [桌面联调脚本](../../tools/smoke_desktop.py)在临时 PostgreSQL 空库验证桌面兼容、同账号移动观看、拒绝与结束、管理台会话计数。首次运行在旧目录重连处超时，保留原超时设置后，HTTP/WS 与 HTTPS/WSS 整轮均通过。
- 实际 Dart 观看服务连接本地临时 HTTPS/WSS 服务端。用模拟 Android 安装和 Windows 主机接受邀请，Flutter 解码 64×64 合成 JPEG，保持 6 秒并转入后台。管理台会话计数先从 0 变为 1，再回到 0，注销后桌面登录列表不再包含手机。本轮未测实体手机、跨公网性能、多实例统计或在用站点。

## 十四、2026-12-29 双向远控、局域网与无线副屏

在同一站点和账号下，手机可请求观看或操作 Windows，也可请求只读副屏。Windows 可以邀请主动接听的 Android。服务端分别核对安装身份、协议版本、会话角色与逐次授权。手机不出现在电脑目录中。原有仅观看客户端不能发送键鼠指令。详见[开发接口](../10-developer-api/01-contract.md)和[代理头部约定](../03-config/02-proxy.md)。

| 回归内容 | 复核原因与结果 |
|---|---|
| 新旧版本与授权 | 手机身份增加了可选角色，需复查旧版观看、拒接、错误模式、撤销和重连。服务端 Rust 工作区测试通过 542 项，另有三项依赖 Windows 分发包、MariaDB 与 OpenLDAP 的测试按既有条件忽略。 |
| 直连与中转 | [桌面联调脚本](../../tools/smoke_desktop.py)在独立 PostgreSQL 空库、一次性账号和模拟设备下运行。HTTP/WS 与 HTTPS/WSS 各通过 25 项。脚本模拟候选与路由确认，核对控制、只读副屏、画质上限及回退。 |
| 客户端互通 | 实际 Dart 客户端与模拟 Windows TLS 端走本机回环。Flutter 解码了 1920×1080 的副屏 JPEG，切断直连后，在同一会话经 WSS 恢复到 1280×720。控制会话的指针、键盘和释放经直连传送，显式中文文本经 WSS 传送。Android 接听使用模拟平台通道，检测接受、输入、传图和注销。 |
| 管理台和网页 | 共用服务端身份与会话统计，需排除协议变更对管理台的影响。依赖按冻结锁文件安装，以两个工作进程复跑前端测试，250 项通过。管理台和网页连接端构建通过，已在开发二进制中逐字节核对两份 HTML 入口。 |

仅在本地开发版验证，未修改用户安装和在用站点。未验证实体手机、真实局域网吞吐、无线丢包或 Windows 驱动插拔。

## 十五、2026-12-29 可用模式与 Android 分段授权

- [设备目录](../../crates/server/src/services/desktop_devices.rs)仅向本人手机返回在线 Windows 端的观看、控制、副屏支持情况和占用状态。检查旧版 v1、仅观看 v2、具备扩展的客户端、邀请占用与释放，避免误导用户。电脑目录和数据库结构不变。
- [实时通道](../../crates/server/src/http/desktop_live/hub.rs)与[手机会话](../../crates/server/src/http/desktop_live/hub/mobile.rs)增加一次系统授权等待阶段。复查同意、重复请求、撤销、断开、超时和迟到应答，等待期间不转发画面。旧版直接接受流程保留。
- Rust 工作区 544 项通过，3 项外部条件测试依原配置忽略。管理台隔离副本冻结安装后 54 套、250 项测试通过，两种构建的 57 份产物均与仓库一致。
- [隔离联调](../../tools/smoke_desktop.py)在本机临时 PostgreSQL、HTTPS/WSS 下通过 25 项业务检查，包含确认直连前的中转预览。另用实际 Dart 服务与模拟设备，验证竖屏副屏切换和控制输入恢复。Android 在第 30 秒同意，再经 6 秒模拟系统授权后可以正常接通。已销毁临时实例和测试账号，未验证系统原生弹窗或真实网络性能。

## 十六、2026-12-29 服务端 v0.1.4 正式发布

[v0.1.4 说明](09-release-014.md)汇总第十三至十五章的管理台、网页连接、同账号手机与 Windows 会话改动。v0.1.3 和 v0.1.4 均使用管理库 298。先备份和升级站点，再切换兼容的客户端。升级时需保持同一 API 进程处理设备查询、邀请和会话。

| 复核项 | 本地结果 |
|---|---|
| 离线包文档 | 网络和代理说明新增的两个链接曾指向包外接口文件。改为指向发行标签下的接口手册后，`python -B tools/test_github_release.py` 9 项通过 |
| 安装记录 | [桌面联调](../../tools/smoke_desktop.py)增加两份手机安装。原有[升级演练](../../tools/verify-desktop-upgrade.sh)只核对四台电脑，现同时检查三台 Windows、一台 macOS、一台 Android 和一台 iOS，保留两个账号、唯一编号及偏好版本检查 |
| 数据与会话 | Windows 本机使用临时 PostgreSQL 17 空库和独立 HTTPS/WSS 回环，25 项联调检查通过。直接执行演练脚本的登记对账 SQL，六条记录与预期一致。测试实例和临时证书已销毁 |

[工作区检查](https://github.com/xjfyt/LumaPierServer/actions/runs/52487782908)与[双架构镜像](https://github.com/xjfyt/LumaPierServer/actions/runs/52487782807)对应[构建提交](https://github.com/xjfyt/LumaPierServer/commit/7d3ae23f1e9ac1e1486d983956ae52935820183d)。Windows 和 Linux 工作区、amd64 和 arm64 离线安装与恢复、双架构 OCI 索引均通过。另在本地运行网页测试 250 项与 Rust 测试 544 项通过，Rust 默认忽略 3 项。

[发布清单提交](https://github.com/xjfyt/LumaPierServer/commit/6e91fc3a2e46cc7a0c484af541c493acb54b18d1)通过[正式包升级演练](https://github.com/xjfyt/LumaPierServer/actions/runs/52491482927)和[工作区复核](https://github.com/xjfyt/LumaPierServer/actions/runs/52491483017)。[标签发布任务](https://github.com/xjfyt/LumaPierServer/actions/runs/52492519675)核对草稿后公开 [v0.1.4](https://github.com/xjfyt/LumaPierServer/releases/tag/v0.1.4)。回读确认正式标签、构建记录与 7 个附件的摘要一致，两个安装包均可通过总清单核对。尚未验证实体手机、无线链路性能和生产环境升级。

[返回文档中心](../README.md)
