# 接口范围与隔离验证

> **状态** — CURRENT · 0.1 系列<br>
> **对应代码** — [路由](../../crates/server/src/http/router.rs)、[角色](../../crates/server/src/http/pro_roles.rs)、[客户端分发](../../crates/server/src/http/client_bundle.rs)、[接口测试](../../tools/smoke_console.py)、[浏览器测试](../../tools/console-smoke/run.mjs)<br>
> **维护提示** — 升级原版应用、管理脚本、身份和权限时重新执行并记录。<br>
> **最后验证** — 2026-12-29（实时通道 58 项 Rust 测试通过，含手机授权计时、目录兼容、直连信令、回退及副屏画质。历史验收按原日期）

## 一、三组调用方

[立项清单](../09-archive/specs/2026-12-12-api-compatibility-design.md)保留 36 项客户端与 65 项脚本操作的源文件位置。表中“有”和“—”仅适用于当时的上游基线。当前新增的管理角色和控制角色路由由单独模块合并，检查时应同时看分路由。

| 接口 | 鉴权与验证 |
| --- | --- |
| `GET /api/client-health` | 启动器登录前检查 API 和数据库。无需凭据，成功和失败响应均带 `Cache-Control: no-store` |
| `GET /health`、`GET /metrics` | 主机内部巡检，分别返回含版本与构建提交的健康信息和 Prometheus 指标。示例代理对两者均返回 HTTP 404 |
| `GET /api/admin/setup/status` | 首次初始化能力。只允许在新的专用测试库运行初始化脚本 |
| `POST /api/login`、`POST /api/currentUser`、`POST /api/logout` | 遵循原生账号、验证挑战和撤销流程。认证后原版 API 使用 Bearer |
| `GET /api/login-options` | 未登录客户端读取字符串数组。`common-oidc/` 后是仅含 `name` 的 JSON 数组，同时保留旧版 `oidc/<名称>` 项。开启网页授权时包含 `webauth`。不返回提供商密钥 |
| `POST /api/oidc/auth` | 传 JSON，`op` 使用登录选项给出的名称，`id`、`uuid` 和 `deviceInfo` 描述请求设备。成功返回浏览器打开的 `url` 和仅供发起端轮询的 `code`，初始请求保留 5 分钟。客户端不能借设备类型创建管理台登录请求 |
| `GET /api/admin/oauth/info`、`POST /api/admin/oauth/confirm` | 使用已登录的管理台会话，分别以查询参数和 JSON 字段 `code` 传入浏览器确认页标识。只处理待确认的网页授权。确认时先复核来源会话，不符合条件或已过期返回业务错误 101。权限见[网页授权说明](../03-config/03-sign-in.md) |
| `GET /api/oidc/callback` | 企业身份源回调。服务端校验授权状态、身份和本站绑定。返回浏览器的页面不包含供客户端轮询的凭据 |
| `GET /api/oidc/auth-query` | 查询参数 `code` 使用发起端保存的完整轮询码。等待期间保留旧版 `No authed oidc is found`，已确认的请求仅可兑换一次。网页授权兑换前再次检查来源会话。成功返回客户端会话，`user.is_admin` 为布尔值。原生单点登录需要补充验证时返回 `type=email_check`、`secret` 和 `tfa_type`，此时应停止轮询。过期或撤销时返回错误。禁止缓存响应 |
| `POST /api/login` 补充验证 | 提交上一步的 `secret`。当 `tfa_type=tfa_check` 时提交 `tfaCode`，当 `tfa_type=email_check` 时提交 `verificationCode`。管理台发起的验证请求只能交给 `POST /api/admin/login`。签发会话前复核账号和身份绑定，禁用密码登录时仍可完成已绑定的企业登录验证 |
| `/api/desktop/` | 桌面版 v0.1.2 至 v0.1.4 通过独立接口领取设备号、查询账号设备、保存偏好和建立实时会话。v0.1.4 另支持同账号手机与 Windows 的会话，见第六节 |
| `/api/users`、`/api/peers`、`/api/device-group/accessible` | 分页与 accessible 查询按访问范围过滤，空结果返回列表 |
| `/api/admin-roles`、`/api/control-roles` | 角色和成员，含 15 个脚本操作。控制角色只接受当前信令可执行的三种限制 |
| `/api/admin/connection-rules/{kind}/{id}` | GET 查询、PUT 变更有向规则。0 用户组、1 设备组、2 用户，编号指对应实体的内部数字 ID |
| `GET /api/admin/my/peer/accessible/list` | 当前账号按归属、个人与组授权得到的只读设备清单。与原有可编辑的自有设备入口分开 |
| `GET /api/admin/user/control-role/{id}/effective` | 完整管理员读取个人限制、分配角色及启用状态、生效限制。保留原路径的 PUT 个人设置 |
| `GET /api/devices` | 脚本设备清单，在授权范围内完成数据库筛选、总数和分页。按组名查找时默认精确匹配，首尾百分号表示包含，单个减号表示空值 |
| `POST /api/admin/connection-grants/preview` | 传 username、device_id，返回 allowed 和 reason。与运行时共用授权判断 |
| `POST /api/server/authorize-connection` | 信令对目标 id 复核。返回 allowed，控制限制非空时附 control_permissions |
| `GET /api/admin/overview` | 仅完整管理员。可传 `days=7`（默认）或 `days=30`，空值、重复或其他值返回业务码 101。成功响应禁止缓存。依赖旧版后台账号访问全站统计的调用方须核对权限 |
| `GET /api/admin/backups` | 管理员读取 `database` 和 `deployment_backup`，响应禁止缓存。非 PostgreSQL 返回空摘要，旧字段 `sqlite` 继续保留 |
| `POST /api/admin/diagnostics/run` | 完整管理员发起只读检查，PostgreSQL 部署可附带 `capacity`。默认阈值和字段见下文 |
| `GET /api/admin/deployment_event/list` | 完整管理员按令牌编号和设备查询登记与分配记录。返回字段仅限 `id`、`token_id`、`peer_id`、`action`、`result`、`created_at` |
| `GET /api/admin/peer/effective-strategy/{row_id}` | 完整管理员按设备行号读取当前策略，命中时附带投递状态，停用或未命中时仍为 null |
| `GET /api/admin/client-bundle/status` 与 `GET /api/admin/client-bundle/windows-x64` | 管理员读取可用状态和公开配置，下载响应带 `X-Checksum-SHA256`，禁止缓存 |
| `/api/audits/{conn,file,alarm,console}` | 原版脚本的四类审计。控制台还提供登录日志和 CSV |

[客户端健康检查](../../crates/server/src/http/observability.rs)不需要请求体，不创建会话。直接读取 HTTP 状态和 JSON。HTTP 200 返回 `{"status":"ok","database":{"status":"ok"}}`，数据库探测出错或超时则以 HTTP 503 返回 `{"status":"degraded","database":{"status":"error"}}`。同一服务实例在两秒内复用一次探测，单次最多等待一秒。旧版本可能返回 HTTP 404，此时无法判断数据库状态。成功响应仅说明 API 与数据库可用，登录、信令和中继需另行验证。

管理接口使用当前控制台登录创建的会话。按接口分别检查 HTTP 状态、业务 code 和实际读回。受限角色无法通过隐藏菜单外的直接请求扩大范围。接口示例应从[联调脚本](../../tools/smoke_console.py)阅读，勿将生产会话放到命令行或公开截图。

## 二、授权与编辑语义

1. 用户组可分别设置 `allowed_incomings` 与 `allowed_outgoings`。设备组只接受入站规则，个人只接受出站规则。省略方向表示保留，显式空数组表示清空对应方向。保存后从两端读回并预览，再由有权限的客户端复查。保存地址簿条目不会添加连接授权。
2. `my/peer/accessible/list` 返回 `id`、`alias`、`hostname`、`os`、`version`、`group_id`、`group_name` 和 `last_online_time`。不返回远端登录名、UUID 或最近 IP。用 `exact_id=true` 配合 `id` 做单设备核对。在线、允许发起连接、已获对方确认分别验证。
3. 先查 `GET /api/admin/control-capabilities`，按返回的 `supported` 和[字段表](../../web/src/features/roles/controlPolicy.ts)核对 13 项限制。仅在旧服务返回 HTTP 404 时使用 `deny_keyboard`、`deny_clipboard`、`deny_file` 三项。控制限制预览的 `personal` 与 `effective` 分别表示个人限制和生效限制。未分配时 `role` 为 null，已分配时含 `guid`、`name`、`enabled`、`info`。启用角色与个人限制按位合并，停用后只算个人限制。新版编辑时通过 `expected_info` 附带读取时的原值，遇到冲突要重新读取后再改。限制只禁止操作，授予连接权限需单独配置。
4. 原生用户创建接口省略 `group_id` 时使用默认组 1，若其已删除则回到未分组。明确提交 0 表示未分组。编辑用户和登录验证开关只更新提交的字段，空的变更请求拒绝。用户组与设备组各自校验名称，去除首尾空白后为 1 至 255 个字符，同类中不可重名。
5. 管理员删除组时，关联用户或设备退回未分组，清理相应规则与策略。操作前确认影响范围。按日检索使用 `from` 和 `to`，格式 `YYYY-MM-DD`，包含结束日。趋势中的桌面连接要求双方标识齐全，日志可能包含其他类型，数量不能直接等同。

### 1、管理表单与状态

| 操作 | 如何处理省略、清空和失败 |
| --- | --- |
| `GET /api/admin/user/list` | 可选 `status=1` 启用、`status=2` 停用。先与姓名、分组条件组合，再计算总数和分页。超过 200 条候选时继续请求下一页 |
| 设备登记与部署 | 默认用户、设备组和策略必须仍然有效。命令行分配需要默认用户。分配失败会回滚本次的额度扣减、策略、设备写入和关联变更 |
| `POST /api/admin/strategy/update` | 请求含 `id` 和要改的字段。缺失或 null 保留，空备注清除备注，`config_options` 和 `extra` 的空对象或空字符串清除对应集合。非空集合是完整替换。可提交扁平对象、对象 JSON 字符串或逗号分隔的 `key=value`。值有逗号时使用对象。无改动字段、状态非 1 或 2、无效配置均拒绝 |
| 策略分配 | `POST /api/admin/strategy_assignment/create`、`update` 需要正数 `strategy_id`。明确解除请用 `delete`，或在兼容入口 `POST /api/admin/strategy/assign` 显式传 0。已不存在的分配再次删除会失败 |
| 文件审计 | `GET /api/admin/audit_file/list` 中 `size_bytes` 使用十进制字符串或 null。已知大小按所有上报条目合计，`size_is_partial` 表示无法确认完整大小。明细及 CSV 的 `reported_files` 最多 10 条，`files_truncated` 只表示服务端截断预览，CSV 的 `size_status` 见[操作说明](../04-modules/01-console.md) |
| 审计批量删除 | `POST /api/admin/{audit_conn,audit_file,login_log}/batchDelete` 传 `ids` 数组。重复编号去重。空数组、非正数或失效编号返回业务错误 101，整批不删除。普通成员的个人记录接口不受影响 |

### 2、PostgreSQL 备份摘要

`deployment_backup.status` 在当前部署中为 `missing`、`unreadable` 或 `verified`，没有开启部署摘要时为 `unconfigured`。只有校验成功才提供 UTC 完成时间和归档字节数。示例使用合成数据。

```json
{"status":"verified","finished_at":"2026-12-12T12:00:00Z","bytes":123456}
```

`GET /api/admin/backups` 的 `data` 还可能包含独立的 `deployment_backup_failure`。它不会覆盖最近一次校验结果。成功重跑后不再返回此字段。失败记录不可读时只返回 `{"status":"unreadable"}`。

```json
{"status":"failed","failed_at":"2026-12-12T15:30:00Z","stage":"archive"}
```

阶段限定为 `stop`、`export`、`archive`、`restart`、`checksum`、`report` 或 `cleanup`。未返回失败字段时还应核对宿主机上的调度记录。摘要不能证明归档仍在、可解密或已恢复。接口不接收路径，禁止通过 `POST /api/admin/backups/run` 操作 PostgreSQL。请在主机按[运维手册](../05-maintenance/01-recovery.md)备份。

### 3、组织和设备

完整管理员使用 `POST /api/admin/user/batch-group` 调整用户组，或使用 `POST /api/admin/peer/batch-group` 调整设备组。提交时保留加载列表时的原分组。数组内 `id` 是用户列表的 `id` 或设备列表的 `row_id`。顶层 `group_id` 为目标，0 表示未分组。

```json
{"group_id":3,"members":[{"id":12,"group_id":2},{"id":17,"group_id":3}]}
```

一批 1 至 100 项，编号不能重复。用户列表以 `can_batch_group` 标出普通用户，服务器提交时再次核对身份、分组和成员资格。原组过期、目标消失或含保护账号时整批失败。成功的 `data.updated` 只统计实际变化，示例中第二项不变，结果为 1。设备所有者不变。重新读取列表并核对新的授权范围。

部署记录列表接受 `page`、`page_size`（最多 100）、`token_id`（0 为未关联）、`peer_id`（精确设备 ID）、`action`（`deploy` 或 `assign`）、`result`（`OK`、`ERROR`、`UNAUTHORIZED`、`INVALID_INPUT`、`ID_TAKEN`）和审计日期 `from`、`to`。按记录编号降序，历史空设备 ID 保留。不要传令牌原文。

非空的生效策略响应保留 `id`、`name`、`source`、`revision` 并增加 `delivery`。旧服务缺少该字段时按未知处理。

| `delivery.state` | `changed_at` 与含义 |
| --- | --- |
| `unknown` | null，旧记录没有观察结果 |
| `waiting` | null，当前版本还没有匹配的投递记录 |
| `offered` | 服务端已提供该版本的时间，客户端仍在报告其他版本 |
| `reported` | 服务端首次观察到本轮版本匹配的时间，无法逐项判定终端应用效果 |

时间按服务端 UTC 序列化。连续相同回报保留原时间。数据库版本 294 在 `strategy_delivery` 添加三个可空字段，保留历史托管键和策略写锁记录。

### 4、精确导出与容量诊断

在 `GET /api/admin/{login_log,console-audit,audit_conn,audit_file,audit_alarm}/export` 保留原筛选参数，可追加 `ids=42,39` 指定本页 1 至 100 个互异正整数。告警使用列表的 `row_id`，其他四类使用 `id`。服务端在同一权限及筛选范围内核对，任一条已失效就返回业务错误 101。按选择导出时客户端必须同时确认 `Content-Type: text/csv` 和 `X-Audit-Export-Scope: selected`。省略 `ids` 时沿用跨页导出，单次最多 1,000 行和 8 MiB。

启用[容量诊断](../05-maintenance/02-operations.md)后，`capacity` 包含当前数据库占用 `database_bytes`、预警线 `threshold_mib` 与 `volumes`。每项包含 `kind`、`available_bytes`、`total_bytes`、`status`。状态为 `ok`、`low` 或 `unknown`。无法测量时对应字节数为 null。接口不返回宿主机路径。关闭功能或数据库类型不适用时整体省略 `capacity`。

### 5、通知投递

完整管理员请求 `GET /api/admin/webhook/deliveries?summary=true&page=1&page_size=20`。可用正整数 `subscription_id` 指定规则，`status` 支持 `pending`、`sending`、`success`、`failed`。状态为空时不筛选，非法值返回业务错误 101。摘要模式每页最多 100 条，响应禁止缓存。

摘要只返回事件与订阅标识、规则名、渠道、状态、HTTP 状态码、尝试次数、时间及错误分类。删除订阅后旧记录保留，规则名可为空。`delivered_at` 为 Unix 秒，0 表示还没有结束时间。只有已尝试并待重试的记录才给出 `next_retry_at`。未传 `summary=true` 的旧接口保留原详细字段，可能包含业务正文，不应写入公开日志。

### 6、WebClient 服务端默认值

后台账号读取 `GET /api/admin/config/server`，完整管理员使用相同路径的 `PATCH` 变更默认值。返回原有 `id_server`、`relay_server`、`api_server`、`ws_host`、`ws_id_host`、`ws_relay_host`、`key` 和 `managed_fields`。后者将托管字段名映射为环境变量名称，旧版响应可能没有它。

- 只发送要改的可写字段。例如 `{"ws_host":null}` 清除通用代理，未提供的字段保持原值。显式空字符串同样清空。
- 旧表单回传与当前值相同的托管字段时允许保存。对托管字段做实际修改会返回业务错误 101，整批不生效，部署值不会写入 YAML。
- 服务端按启动时实际加载的来源判断托管关系。浏览器本地覆盖不调用该更新接口。部署变量对应关系和操作步骤见[配置说明](../03-config/01-network.md)。

### 7、管理库 296 配套接口

| 入口 | 兼容行为和验证要点 |
|---|---|
| `POST /api/heartbeat` | 成功响应加 `max_idle_seconds=45`，单位为秒。自编非 iOS 端取本地设置与上限的较小值。仍支持省略 `conns` 清空活跃快照。旧端可以忽略上限，空闲间隔超过 90 秒仍可能导致误离线 |
| `POST /api/audit/conn` | 可选 `audit_instance` 为每次被控连接生成的非零 UUID，建立、补报和关闭共用，单条事件重试仍使用原 nonce。无效值会报错。旧记录保留空值，旧端同号且会话号也复用时难以区分重连与迟到事件。该字段不作为授权依据，不进入列表和 CSV |
| `GET /api/admin/peer/list` | `row_ids` 可传 1 至 100 个逗号分隔的正 32 位行号，`inspection` 可指定一种巡检条件。两者与设备组授权和其他筛选取交集，非法取值返回业务码 101。个人和可连接列表均不接受这两项。三类列表在 data 中返回与 list 同级的 UTC 秒数 `as_of` |
| `GET /api/admin/device_group/list` | 完整管理员按组编号升序分页。`name` 去除首尾空白后按字面子串搜索，`%`、`_`、`!` 也按普通字符匹配。传 `include_presence=true` 时仅统计当页分组，返回 `data.as_of` 和各行 `presence`，成功响应禁止缓存。默认不查询设备统计 |
| 活跃、连接、文件、告警列表及对应审计导出 | `exact_peer_id=true` 限定当前设备，连接与文件还可传 `exact_from_peer=true`，告警使用 `exact_device=true`。未传保留原模糊检索 |
| `PATCH /api/admin/rustdesk/relayServers` | 完整管理员可随 value 提交 `report_sync=true`，返回 `sync_status` 为 sent、failed 或 skipped，并可查看 sync_error。已保存但下发失败时以相同值和 `retry_saved=true` 重试，值已变化会拒绝。未选择分项结果的旧请求保留原错误语义。下发成功仍须核对运行配置 |
| `GET /api/admin/console-audit/preview` 与 `POST /api/admin/console-audit/cleanup` | 完整管理员预览、确认执行后分别查看 `receipts`。回执沿用所属日志保留设置，详见[清理说明](../04-modules/01-console.md)。旧记录缺少该计数时不猜测历史清理量 |

### 8、管理工作台与设备巡检

工作台的 `totals` 增加未分配设备数 `unassigned_devices`、待审批设备数 `pending_admissions` 和审计时区今日告警数 `today_alerts`。完整管理员可在设备清单传入 `owner_id`，0 表示未分配，正数表示指定账号，响应回显 `data.owner_id`。设备行增加 `owner_id` 和 `owner_name`，个人及受限视图不提供这两个管理字段。

`GET /api/admin/device-admission/list` 可按 `status=pending|approved|revoked` 和 `device_id` 组合查询，服务端在分页前应用筛选并回显 `data.status`。不传状态返回原有范围。

登录设备单独使用[桌面会话接口](../03-config/03-sign-in.md)，与归属、准入和设备授权相互独立。

总览 `totals.devices` 等于 `online_devices`、`offline_devices` 和 `no_heartbeat_devices` 之和。在线指最后心跳在查询时点前 90 秒内，含边界。各设备组的 `presence` 使用同样四项，另含 `stale_devices` 和 `disabled_devices`，空组各项为 0。各次请求独立取时，点击数量打开清单时可能已有新心跳。

| `inspection` | 总览 `totals` 字段 | 规则 |
| --- | --- | --- |
| `offline` | `offline_devices` | 心跳时间为正且距今超过 90 秒。旧筛选 `online=false` 还包含未上报设备 |
| `unreported` | `no_heartbeat_devices` | 心跳时间小于或等于 0 |
| `stale` | `stale_devices` | 曾经上报且距今严格超过 7 × 24 小时，属于离线子集 |
| `disabled` | `disabled_devices` | 设备访问已禁用，与在线状态无关 |
| `ungrouped` | `ungrouped_devices` | 设备组编号为 0，仅出现在全站统计中 |

指定巡检条件后，响应 `data.inspection` 回显生效值。旧服务可能忽略新增参数，界面不接受缺少对应回显的巡检结果，防止按未筛选的清单批量操作。未传时不增加该字段。

总览 `activity` 以 `/api/admin/config/admin` 的 `audit_timezone` 划分自然日，部署默认上海，无效或缺失时区按 UTC。按日期升序返回截至查询时点的连续 7 或 30 天，包含今天，无事件的日期补零。每行含 `day`、`sessions`、`controllers`、`devices` 和 `logins`。旧服务可能始终返回 7 天，调用方需核对实际日期与长度。统计与导出规则见[管理台说明](../04-modules/01-console.md)。

v0.1.4 的 `GET /api/admin/overview` 向完整管理员返回 `data.desktop_live`，只读[当前 API 进程的桌面通道计数](../../crates/server/src/http/desktop_live/hub/overview.rs)。它与既有 `totals`、`activity` 独立，切换 `days` 不改变统计范围。旧站点可能缺少此字段，暂时无法读取时返回 `null`。两种情况都不能按零处理。

| 字段 | 统计口径 |
| --- | --- |
| `online_devices` | 发送通道仍打开、心跳及授权复查均有效的在线终端数 |
| `active_sessions` | 被控端已接受且双方均在线的桌面会话数，不含待确认邀请和工具请求 |
| `watch_sessions` | 进行中会话里仅观看的数量，已计入 `active_sessions` |
| `used_slots`、`slot_limit` | 当前占用和上限。待确认邀请、进行中会话、文件或电源任务、应用目录交换共用名额，释放后扣减 |

最近登录和最近连接各返回至多 6 行。登录总数、趋势及最近登录均排除已删除记录。`recent_logins[].display_name` 优先用当前昵称，回退到用户名。`recent_connections[].peer_name` 和 `from_name` 是当前目标及来源设备的别名或主机名，缺失时为空，不能用作历史身份依据。`end_status` 和 `duration_seconds` 与连接审计共用口径，结束状态为 `closed`、`active` 或 `unknown`，无法确认的耗时为 null。上述查询没有写入副作用，无需新增数据库迁移。

## 三、重现原版脚本联调

使用一个全新的独立部署目录，端口前缀 251，主库 PostgreSQL。测试机隔离且回环可访问，已克隆受信的 [RustDesk 基线脚本](https://github.com/xjfyt/LumaPier/tree/c0640735cf9efd83924f974d0eda8e614519b7ba/res)。测试会创建管理员、合成账号、设备及策略，并在测试组内修改和删除记录。

```bash
python3 -m venv /tmp/lumapier-qa-env
/tmp/lumapier-qa-env/bin/python -m pip install requests==2.34.2 tzdata
/tmp/lumapier-qa-env/bin/python tools/smoke_console.py --empty-qa-port 25114 --rustdesk-res ../LumaPier/res
```

脚本检查回环、高端口和空库状态。仅在已隔离的测试网络，存在名为 `lumapier-qa-mail`、端口 1025、禁止向外投递的收件器时，首次运行附加 `--qa-mail-sink`。默认跳过邀请，完整验证时使用另一个全新实例。原始脚本以进程内入口执行，账号和临时会话不出现在操作系统命令行或结果中。

可选的 `--qa-notification-sink` 只适用于相同的独立空库。按[镜像检查脚本](../../tools/verify-image.sh)先在私有测试网络启动[一次性回调接收器](../../tools/smoke_notifications.py)。主机名和网络别名都用 `lumapier-qa-notify`，不要发布端口。检查两次成功回执、一次拒收、按状态和规则翻页、删除后历史与摘要字段。只有测试规则与合成数据参与。

## 四、浏览器联调

在空白 CI 运行器或独立测试机准备第二套未初始化的 PostgreSQL 部署，前缀为 331，回环端口为 33114。此测试会创建管理员、设置验证器、修改权限、发出测试邀请并下载 CSV。不能复用上一步已初始化的实例。需要 Node 24 和本地 Chromium 系浏览器。测试收件器仅在该 Compose 网络内使用 `lumapier-qa-mail:1025`，若需要核对收件人，将收件器的 HTTP 端口仅映射到 `127.0.0.1:38025`。

```bash
npm ci --prefix tools/console-smoke --ignore-scripts --no-audit --no-fund
export CHROME_BIN="$(command -v google-chrome)"
LUMAPIER_CONSOLE_QA=1 LUMAPIER_QA_MAILPIT=1 node tools/console-smoke/run.mjs
```

缺少本地收件器时把 `LUMAPIER_QA_MAILPIT=1` 换成 `LUMAPIER_QA_SKIP_MAIL=1`。此时结果须注明跳过了邀请。仅在容器共享同一隔离测试网络命名空间时使用 `LUMAPIER_QA_PORT=21114`。脚本拒绝已初始化实例，不输出身份信息、原始页面或截图。[镜像验证流程](../../tools/verify-image.sh)提供从空白运行器开始的完整步骤。

若要验证备份页，在第二套新部署初始化管理员之前先按手册运行一次 `bash backup.sh`。确认目录中只有这一份归档，将 `stat -c %s backups/*.tar.gz` 取得的字节数作为 `LUMAPIER_QA_BACKUP_BYTES` 传给浏览器测试。脚本核对时间、大小、页面只读状态、数据库占用和六个目录的容量。请保留正数预警线。浏览器还检查批量移组预览、受保护账号、五类筛选导出和管理、登录日志的本页条目顺序。

## 五、证据含义

[操作清单与执行器](../../tools/smoke_operations.py)记录实际方法及归一化路径，逐项核对 M01 至 M65，重复请求按一种计算。另有[组合角色测试](../../tools/smoke_roles.py)检查范围、回滚、独立撤销、告警筛选和 CSV。只传 `--empty-qa-port` 运行最小自建检查，不计官方脚本覆盖。

36 项客户端清单主要用于路由和版本核对。其中一部分经过原生客户端和 Web 真机路径，另一些由 Rust 集成测试或合成请求验证。尚未逐平台完成全 36 项行为回归。账号登录、分组、地址簿、策略、连接审计和浏览器远控的实测结果见[验收记录](../08-progress/01-acceptance.md)。

## 六、LumaPier 桌面设备与协助

### 1、身份与目录

本节前四小节说明电脑之间的连接。v0.1.4 新增的手机观看、控制、接听和副屏仅适用第 5 小节列出的能力。

使用[原生登录](../03-config/03-sign-in.md)返回的会话，只传一个 `Authorization: Bearer <登录令牌>`。不接受 `api-token`。登录时提供 `id=lumapier-desktop:<设备名>`、按站点持久化的随机 UUID v4 和 `deviceInfo.os`（Windows、macOS 或 Linux）。服务端复核当前账号、登录令牌及对应的原生登录记录。密码和 SSO 登录走同一登记路径。

| [桌面接口](../../crates/server/src/http/desktop_devices.rs) | 请求与结果 |
| --- | --- |
| `POST /api/desktop/remember` | Windows 和 macOS 完成可续期的原生登录后，在注册设备前提交空 JSON 对象 `{}`。返回 `code=0` 和新的 `access_token`，原令牌立即失效，`session_id` 不变 |
| `POST /api/desktop/register` | 传空 JSON 对象。返回 `code=0` 和十位数字字符串 `id`。同账号、同安装标识重复登记保留编号，设备名和平台可更新。同名不同安装分别发号 |
| `GET /api/desktop/devices` | 返回 `code=0`、`scope=owned`、`local_id`、`total` 和含本机的 `data`。每行有 `id`、`row_id`、`owner_guid`、`owned`、`status`、`info.device_name`、`info.os`、`online` 和 `preference`。客户端按 `local_id` 区分本机 |
| `POST /api/desktop/preference` | 传设备 `id`、`expected_version` 和至少一个 `alias` 或 `favorite`。备注最多 128 个字符。成功返回 `code=0`、`id`、`alias`、`favorite` 和递增的 `version`。并发冲突时重新读取后核对 |

[目录服务](../../crates/server/src/services/desktop_devices.rs)仅查询本人登记，管理员也不例外。编号不作为凭据。登录会话编号、旧 `peers` 和个人偏好没有转换关系。上述接口禁止缓存，请求体上限 2 KiB。登录失效时重新登录。HTTP 403 表示资格或记录归属不符，409 的 `registration_required` 表示需先登记，`preference_changed` 表示版本冲突。400 的 `invalid_preference` 表示偏好无效，503 的 `storage_unavailable` 表示存储暂不可用。

[桌面专用会话](../../crates/server/src/services/desktop_sessions.rs)仅限使用当前账号的 `GET /api/user/info`、`POST /api/logout`、桌面登记、目录、偏好、实时通道和[登录设备查询及撤销](../03-config/03-sign-in.md)。不得再次兑换、签发其他凭据或进入管理台。数据库仅保留专用令牌的摘要。不要记录请求头、令牌或完整响应。

完整且可续期的密码或 OIDC 登录可兑换。由浏览器会话授权且受其到期时间约束的 Web SSO 不能兑换。客户端收到明确不支持或无兑换资格的响应（HTTP 404、405、403）才可按原有效期继续使用原会话。兑换响应丢失时原令牌可能已经失效，需重新登录。

有效期从签发或最近一次续期起算 30 天。授权请求或在线通道复查时自动续期，最多每 24 小时更新一次。撤销、过期、账号停用、要求改密或二次验证状态不匹配均会阻止继续使用。原有登录不自动转为专用会话。

### 2、实时会话

在登录站点使用 [WSS 升级](../../crates/server/src/http/desktop_live.rs)请求 `GET /api/desktop/live`，沿用同一认证头。支持协议 v2 的桌面端另发一个 `X-LumaPier-Desktop: 2` 请求头，支持应用目录时再加一个 `X-LumaPier-Catalog: 1`。拒绝携带 `Origin` 的请求。重复连接返回 HTTP 409。收到 `ready` 后核对 `id`。桌面客户端约每 5 秒发送 `ping`，服务端回复 `pong`。超过 16 秒未收到应用心跳时设备失去在线资格。服务端约每 4 秒复查登录和安装记录，复查失败断开连接。

1. 主控发送 `call`，包含目标 `id` 和布尔值 `watch`。本人不能呼叫本机，每台设备同一时间最多参与一场会话或邀请。主控收到 `waiting`，目标收到带来源名称、编号、是否同账号 `same` 和观看标记的 `offer`。服务端计算账号关系。
2. 只有被控端能用该次 `sid` 发送 `accept`。同账号自动接受时仍需被控端返回 `accept`。跨账号需当次同意。未接受的邀请约 35 秒超时。
3. 双方收到 `started` 后才可传输画面。WSS 中转时，被控端发送以 36 字节会话编号开头的二进制消息，默认传输完整 JPEG。会话编号之后的全部内容最多 1 MiB，含可选区域帧或 H.264 封装。主控通过 `input` 发送鼠标、按键或释放事件，观看模式不转发输入。[控制消息](../../crates/server/src/http/desktop_live/protocol.rs)使用 JSON，`type` 标识类型，客户端发给新版服务端的单条文本消息上限为 1280 字节，只有 `catalog_result` 可放宽到 416 KiB。
4. 任一方可发送带 `sid` 的 `end`，包括拒绝尚未接受的邀请。检查 `ended` 中的 `reason`，区分 `unavailable`、`busy`、`declined`、`timeout` 和 `closed`。退出、撤销、网络断开和进程重启后，旧会话不能恢复，须重新邀请。

[在线表和转发](../../crates/server/src/http/desktop_live/hub.rs)位于单个 API 进程，代理需同时转发 HTTPS 与同源 WSS。TLS 保护传输，服务端能读取转发内容。原生桌面授权和[旧控制台权限](../04-modules/01-console.md)分开。

### 3、桌面协议 v2

仅当两端升级请求各带一个值为 `2` 的版本头，且被控端已接受邀请时，服务端才在 `started` 中附加 `v=2` 和布尔值 `same`。客户端应依据该响应启用扩展。旧服务端、混用 v0.1.1 或代理未转发版本头时，继续使用仅含 `type` 与 `sid` 的原有响应和 WSS 中转，不发扩展消息。服务端根据登录账号判定 `same`，不采信客户端声明。

| 消息 | 方向和约束 |
| --- | --- |
| `profile` | 主控发给被控端。`height` 可取 540、720、900、1080、1440、2160，`quality` 为 30 至 95，`fps` 为 5 至 60，`auto` 为是否自适应的布尔值。`mbps` 省略或为 0 表示自动带宽，转发时省略该字段。只有双方协商拼图模式才可设为 1 至 100 的整数（Mbps）。未协商时携带非零带宽或数值超出该范围，整条配置不会转发。限制传输画面，不修改系统显示设置。观看模式也可调节 |
| `frame_ack` | 双端协商区域帧后，主控通过 WSS 向被控端确认已解码的完整底图，`base` 为非零的 32 位无符号整数。每个会话每秒最多转发 10 次，观看模式可用 |
| `avc_refresh` | 协商关键帧恢复后，仅主控可经 WSS 发送 `type` 和 `sid`，请求被控端发送独立关键帧。观看模式同样可用。每个会话两次转发至少间隔 1 秒 |
| `avc_stop` | 协商 H.264 后，仅主控可经 WSS 发送 `type` 和 `sid` 请求回退。观看模式同样可用。服务端只向被控端转发一次，本次会话不能再次启用 H.264 |
| `feedback` | 仅在双方协商接收反馈后，由主控经 WSS 发给被控端。每个会话每秒最多转发 3 次，观看模式也可用 |
| `probe`、`echo` | 主控发送带 `seq` 的探测，被控端回送同一个无符号 32 位序号，供主控计算往返延迟 |
| `lan` | 仅同账号，每端各发一次。`cert` 为 Base64 编码的会话公钥证书，编码后最多 900 字节。`addrs` 含 1 至 4 个不重复的 IPv4 地址和端口组合，默认仅接收私有 IPv4 地址，协商成功后可混入下述 Tailscale 地址，端口至少为 1024。仅发送公有信息，禁止传送私钥 |
| `relay` | 同账号任一端通知对方回退到 WSS 中转。服务器仅转发首次通知，此会话不再交换直连候选 |

以上消息均带当前 `sid`。同账号客户端只尝试对方公布且经本地路由检查的候选。v0.1.2 仅使用同一私有 IPv4 子网。v0.1.3 和 v0.1.4 优先同子网，另支持[受限的跨子网候选](../03-config/01-network.md)与独立协商的 Tailscale 路径。主控先连接，被控端在未选定连接时可从公布的端口反向发起握手。两个方向都核对本次会话的证书和地址端口，最终只确认一条 QUIC 流。跨账号始终由站点中转。直连仍需 WSS 保持在线和复查授权。应区分两类中断，端间 UDP 不可用可回退中转，WSS 断开则终止会话。

**可选 Tailscale 候选**　同账号两端均在 v2 升级时发送唯一的 `X-LumaPier-Tailnet: 1`，接受邀请后 `started` 才包含 `tailnet=true`。双方可在同一条 `lan` 消息中混合局域网地址和 `100.64.0.0/10` 内的候选，总数仍不超过 4。排除首尾地址及 [Tailscale 保留地址](https://tailscale.com/docs/reference/reserved-ip-addresses)中的 `100.100.0.0/24`、`100.100.100.0/24`、`100.115.92.0/23` 和 `100.101.102.103`。候选中存在不允许的地址时，整条消息不转发。服务端只核对账号和消息范围，客户端仍需核对本地接口和路由。Tailscale 底层可能使用中继，服务端无法据此判定物理路径。

**可选接收反馈**　两端均在 v2 升级时发送唯一的 `X-LumaPier-Feedback: 1`，接受邀请后 `started` 才包含 `feedback=true`。同账号和跨账号会话都可使用。消息携带 `sid` 以及四个必填的非负整数，接收码率 `kbps` 最高为 1,000,000，采样区间内的接收帧数 `received` 和解码帧数 `decoded` 各不超过 240，解码耗时 `decode_ms` 不超过 5,000 毫秒。帧的接收和解码可能跨越采样区间，两个计数独立检查。反向反馈、越界值和超频样本不转发。此扩展与候选及图像格式独立，不增加控制权限。

**可选 H.264**　同账号或跨账号会话双方均在 v2 升级时发送唯一的 `X-LumaPier-AVC: 1`，且被控端接受邀请后，`started` 才包含 `avc=true`。该能力独立于 JPEG 区域帧和接收反馈。客户端仍可随时发送完整 JPEG。未协商时禁止发送 H.264 或 `avc_stop`。

**可选关键帧恢复**　双方已协商 H.264，且两端还各自发送唯一的 `X-LumaPier-AVC-Recovery: 1` 时，`started` 才包含 `avc_recovery=true`。中转队列丢弃的预测帧可能造成后续序号不连续。主控可在检测到缺帧时通过 `avc_refresh` 请求新关键帧，服务器仅转发请求，不生成画面或修改 JPEG 底图确认。未协商、未接受邀请、会话已失效、反向和超频请求均不转发。该恢复请求与 `avc_stop` 相互独立，停用后不再接受本次会话的恢复请求。

中转的每条 H.264 消息在 36 字节会话编号后依次携带 `LPH1`、非零序号（4 字节）、标记（1 字节，0 为普通帧，1 为关键帧）、传输宽高与原屏宽高（各 2 字节）及一个 Annex B 访问单元。整数均为大端无符号数。传输尺寸各为 64 至 4096 的偶数，总像素不超过 3840×2160。原屏宽高各为 1 至 65535。载荷以 `00 00 01` 或 `00 00 00 01` 开始。中转校验封装与起始码，实际解码、尺寸和帧依赖检查由主控完成。

**双向收发**　同一条 WSS 连接的[发送和接收](../../crates/server/src/http/desktop_live/transport.rs)分别推进。向主控写入画面尚未完成时，服务端仍可读取反向输入、反馈和结束指令。每条连接最多有一条在写的应用消息，取下一条消息时重新校验会话。已交给底层发送的部分无法撤回，终端仍须丢弃已结束会话的在途数据。每 4 秒复查授权时双向暂停，身份或连接代次不匹配、复查失败或写入超时均关闭连接。此改动不改变消息结构或权限范围。

中转为每个会话保留最多 4 张待发画面，合计不超过 1 MiB（不计会话编号）。依赖帧按到达顺序排队。为避免同一批到达的消息占满[待发队列](../../crates/server/src/http/desktop_live/hub.rs)，第 4 张入队后，被控端的接收循环在锁外短暂等候主控端取走一张，超时设置为 2 毫秒。队列仍满时丢弃后续依赖帧，直至有空位，不为每次丢帧重复等待。提前触及字节上限也会丢帧。关键帧或有效的 JPEG 更新会替换积压画面。

若仍有序号中断且已协商关键帧恢复，主控优先请求 `avc_refresh`。无法恢复或解码失败时，主控可发送 `avc_stop`。服务端停止转发此会话的 H.264 数据，丢弃尚未发送及迟到的 H.264 帧。端侧须处理已离开服务端的在途数据，并在直连路径上执行同一回退。

**可选区域帧**　两端均声明 v2，且各自仅发送一个 `X-LumaPier-Regions: 1` 时，接受邀请后的 `started` 才增加 `regions=true`。没有该标记时 JPEG 仅传完整画面，不发送 `frame_ack`。该协商与应用目录及局域网直连独立，不改变观看和输入权限。

完整底图的 JPEG APP15 数据为 `LPK1`、原屏宽高（各 2 字节）和底图编号（4 字节）。仅在主控确认后，被控端才可相对此底图发送独立的矩形更新。直连时确认仍经 WSS 传递。除会话编号外，矩形更新依次包含 `LPR1`、已确认底图编号（4 字节）、`x`、`y`、宽、高（各 2 字节）及矩形 JPEG。以上二进制整数均为大端无符号数。宽高须大于零，右边界不得超过 3840，下边界不得超过 2160。

中转只检查会话、角色、协商结果、底图编号、矩形边界及 JPEG 首尾。服务端不解码图像，不保留底图。主控需核对矩形未超出已缓存底图且解码尺寸与矩形一致。未确认、编号过期或未协商的矩形不会转发。JPEG 排队时只保留最新画面，接收端须始终基于已确认的完整底图还原，不能依赖上一块矩形。

**可选多区域拼图与手动带宽**　主控和被控端都支持区域帧，且各自仅发送一个 `X-LumaPier-Atlas: 1` 时，`started` 在 `regions=true` 之外增加 `atlas=true`。该标记同时表示可以使用手动带宽、多区域拼图和垂直滚动复用。旧版客户端仍可按双方的共同能力传输完整帧或单个区域。

拼图把同一底图上多处变动合并成一张 JPEG，复用上述 `frame_ack`、会话方向、底图编号和 1 MiB 总量约束。会话编号之后依次为 `LPA1`、底图编号（4 字节）、拼图宽高（各 2 字节）、矩形数量（1 字节，2 至 32）、对应数量的矩形记录和 JPEG。每条记录由 6 个 2 字节大端无符号整数构成，依次为底图目标左上角 `x`、`y`、宽、高、拼图来源左上角 `src_x`、`src_y`。宽高非零，拼图和底图目标矩形均须在 3840×2160 范围内，每块来源矩形不得超出拼图，累计面积不得超过拼图面积。接收端还需核对解码尺寸和真实底图边界。

**垂直滚动复用**　`atlas=true` 的会话还可发送 `LPS1`。会话编号之后依次为 `LPS1`、已确认底图编号（4 字节）、一条复制记录（12 字节），然后是与 `LPA1` 相同的拼图尺寸、矩形数量、矩形记录和 JPEG。此时允许 1 至 32 个矩形，1 MiB 上限包含复制记录和拼图头。

复制记录同样使用 `x, y, w, h, src_x, src_y`，但来源坐标指向已确认的完整底图。主控先从原底图复制该块像素到目标位置，再用拼图矩形覆盖相应位置。复制必须满足 `x == src_x` 且 `y != src_y`，宽高须大于零。服务端同时约束来源和目标不得超出 3840×2160。主控还需核对两者都在实际底图内。无论前一个滚动包是否送达，本次复制都从已确认的底图取像素。

### 4、快速启动、文件和电源请求

支持设备工具的服务端为 v2 客户端在 `ready` 中增加 `tools=true`。这只表示本站支持工具，目标设备仍须在线、属于同一账号且支持 v2。旧版 `ready` 无该标记，不能据此使用工具。消息均经本站 `/api/desktop/live` 传递。文件和电源使用[独立请求](../../crates/server/src/http/desktop_live/tasks.rs)，不能占用已有远控会话的编号。

**应用目录协商**　同时声明桌面 v2 和应用目录 v1 的客户端收到 `ready.catalog=true`。单有 `ready.tools=true` 不足以请求目录或启动应用。旧端未声明目录能力时可继续连接普通桌面。服务端不转换旧版应用枚举。

[应用目录请求](../../crates/server/src/http/desktop_live/catalog.rs)要求双方同账号、在线、空闲且都声明目录能力。请求间隔至少 2 秒，独立于 `call`。等待期间不能同时远控、传文件或请求电源操作。目录请求完成后可以直接发起控制会话。

| 消息 | 方向和字段 |
| --- | --- |
| `catalog_request` | 请求设备发起，`peer` 为目标设备编号，`rid` 为本次请求编号 |
| `catalog_offer` | 服务器转给目标设备，保留 `rid`，将 `peer` 设为请求设备编号 |
| `catalog_result` | 目标返回 `rid` 和 `apps` 数组，服务器核对归属和格式后只转发给请求方，不缓存应用目录 |
| `catalog_cancel`、`catalog_error` | 请求方用 `catalog_cancel` 取消，目标方用 `catalog_error` 拒绝。取消、拒绝、断开或 120 秒超时会清理请求，仍在线的双方收到带 `rid` 的 `catalog_error`。对端忙或缺少目录能力时只通知发起方 |

`apps` 最多 48 项，每项仅含 `id`、`name` 和 `icon`。应用标识 `id` 与请求编号 `rid` 都是 32 个小写十六进制字符。应用标识不能重复。名称非空且不超过 64 个字符，不含路径分隔符、冒号、控制字符或受限的文本方向标记。图标可为空字符串，否则应为标准 Base64 编码的静态 PNG，编码后最多 8192 个字符，宽高均不超过 128 像素。安装路径、启动参数和未授权的应用不进入目录。

**应用启动**　目标电脑按站点、账号和请求设备保存本机授权。首次由用户勾选允许分享的应用，后续只返回仍获授权的项目。撤销授权后需重新申请。控制端点击快捷项，进入同账号的非观看控制会话并收到首帧后，才发送带当前 `sid` 和应用标识 `app` 的 `app` 消息。目标端再次核验授权及本机应用，返回含相同 `sid`、`app` 和布尔值 `ok` 的 `app_result`。每场控制会话最多一次请求及一次对应结果。成功只表示启动请求已交给操作系统，不能据此判断应用窗口是否出现。

**文件和电源请求**　发送前双方都应空闲。与 `call` 共用 2 秒发起间隔。邀请和传输中的无进度超时均为 60 秒。服务端给双方分配同一任务 `sid`，告知目标方发起设备的 `id` 和显示名 `peer`。

| 操作 | 发起方 | 服务端通知和目标方响应 |
| --- | --- | --- |
| 发送一个文件 | `file_offer` 携带目标 `id`、文件名 `name`、字节数 `size` 和 `sha256` | 发起方收到 `file_waiting`，目标收到 `file_offer`。目标用户选择新路径后发 `file_accept`，双方收到 `file_started` 才可传数据 |
| 请求打开系统电源窗口 | `power_request` 携带目标 `id` 及 `action`，仅 `restart` 或 `shutdown` | 发起方收到 `power_waiting`，目标收到 `power_offer`。目标用户手动同意后，客户端发 `power_result` 和布尔值 `ok`。收到 `power_ended` 且原因为 `completed` 后，目标端才尝试打开系统窗口。成功仅表示目标用户已同意请求 |

文件名只含基础名称，长度为 1 至 240 个 UTF-8 字节。文件大小为 1 字节至 64 MiB。摘要为 64 位小写十六进制 SHA-256 字符串。文件仅经 WSS 中转，服务端可接触中转内容。发送方按顺序逐块等待确认。

1. 每个二进制块依次包含 ASCII 标志 `LPF1`、36 字节 UUID 文本 `sid`、8 字节大端无符号起始偏移和 1 至 65,536 字节文件内容。首块偏移为 0。
2. 接收端用 `file_ack` 携带 `sid` 和 `offset`，表示累计接收字节数。服务端核对进度、转发确认。接收端校验文件摘要并保存成功后才确认最后一块。最终确认后双方收到 `file_ended`，原因为 `completed`。
3. 双方可发送带任务 `sid` 的 `file_end` 或 `power_end`。终态为 `file_ended` 或 `power_ended`，`reason` 区分 `completed`、`failed`、`closed`、`declined`、`timeout` 和 `invalid`。未建立任务时仅发起方收到不带 `sid` 的终态，原因可能是 `busy`、`unavailable` 或 `invalid`。

### 5、同账号手机与 Windows 连接

先升级服务端，再升级配套的 Windows 和移动客户端。本节从服务端 v0.1.4 起适用。原有 Android、iOS 登录及浏览器不会自动得到新通道的访问资格。移动安装仍使用原来的观看身份登记，新增能力只对明确声明该能力的本次连接有效。

| 步骤 | 请求和结果 |
| --- | --- |
| 登录 | `POST /api/login` 使用 `type=account`、账号密码、`id=lumapier-viewer:<显示名>`、独立的按站点保存的规范小写 UUID v4（`uuid`）和 `deviceInfo`。其中 `type=client`，`os` 为 `Android` 或 `iOS`。显示名非空、最长 96 字节。按站点要求完成验证，后续使用同一 Bearer 会话，不调用 `remember` |
| 登记 | `POST /api/desktop/register` 提交 `{}`。重复登记保留十位字符串 `id`，不能把同一安装标识在电脑与手机之间转换 |
| 目录 | `GET /api/desktop/devices` 返回本人 Windows 电脑，沿用第 1 小节的行格式。在线电脑可附带 `capabilities`。`local_id` 应匹配移动端登记编号，`data` 中不含手机自身。电脑目录不显示手机。移动端不能写偏好 |
| 上线 | `GET /api/desktop/live` 采用同源 WSS，双方均带唯一的 `X-LumaPier-Desktop: 2`。核对 `ready.id` 并保持第 2 小节的心跳。手机发起方须见 `viewer=true`，Android 接听方须见 `android_host=true` 且无 `viewer`。角色或所需能力缺失时停止。登记返回 403 或 404 时核对身份及站点版本 |
| 退出 | `end` 结束邀请或会话。断线、收到 `ended` 或撤销生效时须停止采集与输入，关闭直连，清空画面和解码队列。手机可通过 `POST /api/logout` 退出登录，桌面端可[查看并撤销手机登录](../03-config/03-sign-in.md)。手机不能查询或撤销其他登录 |

**能力与方向**　升级时每个可选头只发一次，值为 `1`。`ready` 返回本连接已启用的能力，只表示本站支持该模式。邀请仍须目标在线、同账号、支持对应模式并发回 `accept`。

| 请求 | 声明与权限 |
| --- | --- |
| 手机观看 Windows | `call` 提交目标 `id` 与 `watch=true`，无需下列扩展。可与旧版 v2 观看端或 Windows 互通。旧端只接收其原有字段，新 Windows 仍能识别旧手机的观看邀请 |
| 手机控制 Windows | 两端声明 `X-LumaPier-Mobile-Control: 1`，对应 `mobile_control=true`。手机发送 `watch=false`，Windows 须逐次确认 |
| 手机作为副屏 | 两端声明 `X-LumaPier-Display: 1`，对应 `display=true`。手机发送 `watch=true` 和 `display=true`。由 Windows 用户确认并选择独立扩展屏。不可控制，也不回退到主屏 |
| Windows 连接 Android | 手机切换到前台接听，关闭发起连接后用原编号单独上线，声明 `X-LumaPier-Android-Host: 1`，不得同时声明控制或副屏。Windows 声明 `X-LumaPier-Mobile-Control: 1`，输入该手机编号并指定 `watch=true` 观看或 `watch=false` 控制。Android 逐次确认并取得所需系统授权后才可接受。iOS 和发起模式的手机不能接听 |
| 优先局域网 | 两端声明 `X-LumaPier-Mobile-LAN: 1`，对应 `mobile_lan=true`，适用于上述两种方向。保持 WSS 在线，未协商时服务器向 Windows 发送 `relay` |

**连接前的能力提示**　[手机目录](../../crates/server/src/services/desktop_devices.rs)仅对同账号在线电脑返回 `capabilities`。四个布尔字段 `watch`、`mobile_control`、`display`、`busy` 分别表示支持手机观看、支持操作、支持副屏协议和连接被占用。前者要求 v2，操作和副屏还需对应的扩展声明。副屏的实际可用性由 Windows 在授权时核验。等待确认的邀请也占用连接。旧站点缺少整个字段时按未知处理，仍以实时协商为准。离线、撤销或登录变化后需重新获取目录。

**邀请与确认**　`offer` 使用 `watch` 标明请求，`started` 只在获准控制时给出 `control=true`。双方核对 `sid`、`v=2`、`same=true` 和模式。新版移动会话还在 `offer` 与 `started` 标明 `mobile=true`，仅在生效时附加 `display=true`、`mobile_lan=true`。控制、副屏和接听必须核对这些标记，普通观看允许旧版消息。跨账号、不支持的平台或模式均返回 `ended` 和 `unavailable`，不会静默改成观看或共享主屏。

**Android 系统授权**　新版站点仅在 Android 接听连接的 `ready` 中声明 `android_authorizing=true`。手机用户在邀请的 35 秒内点同意后，手机发送 `{"type":"authorizing","sid":"…"}`。站点核验当前被邀手机、会话和期限，首次确认时改用 45 秒的系统授权时限，并只向该手机原样应答。手机收到对应应答后再申请系统权限。重复请求不能续期。双方继续心跳，用户取消、过期或断开后停止。只有手机完成系统确认并发送 `accept`、双方收到 `started` 后才能共享。旧手机直接发 `accept`，旧站点未声明此能力时手机跳过新信令，均沿用 35 秒总时限。

**局域网切换**　`started.mobile_lan=true` 后，Windows 在 WSS 发送一次 `mobile_lan`，携带 `sid`、`cert`、`addrs` 和 `nonce`。临时证书为 Base64 编码的 DER，编码后不超过 900 字节。只接受 1 至 4 个不重复的私有 IPv4 地址与端口组合，端口至少 1024。一次性握手值为 32 个随机字节的标准 Base64。整条消息仍限 1280 字节。不得记录正文或发送私钥。

手机发起请求且 Windows 已同意时，协商期间允许通过 WSS 转发所选屏幕的完整 JPEG 预览。新版手机仅展示预览，等待切换完成和新画面就绪再开放已授权的操作。副屏始终只读。

手机核对本机路由和本次证书，通过端间 TLS 握手后在 WSS 发送 `mobile_connected`。服务器通知 Windows 并暂停 WSS 画面及 `input` 转发。任一端发 `relay` 后以 WSS 中转，丢弃旧路由中待转发的画面与输入，本次会话不再重试直连。候选交换、确认、心跳、画质和文本提交仍经可信站点。站点能读取过站消息，直连不取消授权复查。

**媒体和输入**　WSS 帧为 36 字节会话编号和最多 1 MiB 的完整 JPEG，首帧可能早于画质请求到达。手机发起的 `profile` 默认限高度 540 或 720、每秒 5 至 30 帧、质量 30 至 95、`mbps=0`（可省略）。仅已直连的副屏另可请求高度 900 或 1080、每秒 5 至 20 帧，仍使用自动带宽。回退时丢弃在途的高分辨率请求，手机重发 720 档。Windows 连接 Android 时使用第 3 小节的基础画质范围和自动带宽，Android 可按本机能力下调。

仅已接受的控制会话允许发起方发送合法 `input`。手机控制 Windows 时另可通过 WSS 提交 `{"type":"text","sid":"…","text":"你好"}`，每秒最多 8 次，每次 1 至 256 个 UTF-8 字节，禁止控制字符和双向文本控制符。不传剪贴板。移动会话不协商电脑间 QUIC、Tailscale、区域帧或 H.264，不提供文件、电源、应用目录和启动操作。详见[移动协商](../../crates/server/src/http/desktop_live/hub/mobile.rs)、[旧版观看测试](../../crates/server/src/http/desktop_live/mobile_tests.rs)和[双向会话测试](../../crates/server/src/http/desktop_live/mobile_session_tests.rs)。

### 6、独立空库联调

另外准备一个**未初始化、可丢弃**的 PostgreSQL 部署，将 API 仅映射到回环高端口。确认测试网络与外部邮件、回调及真实设备隔离。以下命令在独立的 Python 环境中执行，不能复用第三或第四节已初始化的库。

```bash
python3 -m pip install requests==2.34.2 tzdata 'websockets>=15'
LUMAPIER_DESKTOP_QA=isolated-postgresql python3 -B tools/smoke_desktop.py --empty-qa-port 35114
```

[联调脚本](../../tools/smoke_desktop.py)初始化测试管理员、创建另一账号，用同名的两台模拟 Windows 电脑、一台模拟 macOS 电脑和另一账号的测试客户端，检查重复登记、目录、偏好、在线状态、自连拒绝、邀请确认、跨账号拒绝、观看、撤销及下线。另验 v1 与 v2 混用、画质参数、往返探测、同账号混合候选、Tailscale 保留地址拒绝、主控接收反馈、回退通知、区域帧和拼图协商、垂直滚动复用、手动带宽配置、确认方向和旧底图编号丢弃。H.264 使用模拟封装，核对协商、连续转发、主控回退、迟到帧丢弃及 JPEG 恢复，不验证真实视频解码。工具检查使用合成应用目录、内存文件和模拟启动、电源消息，不操作本机桌面。画面、输入和直连候选也使用合成数据。真实 QUIC、另存为、应用启动和系统电源窗口需在测试机单独验证。脚本直连回环 HTTP 和 WS，需另验[真实代理升级](../03-config/02-proxy.md)与[端侧权限](../11-hosts/01-support.md)。

移动部分使用模拟 Android、iOS 和 Windows 客户端，核对目录、新旧版本交叉观看、双向控制的同意与拒绝、中文文本、副屏、撤销、JPEG 中转及管理台计数。两个连接方向都用合成候选检查局域网信令和回退。副屏在模拟直连后请求 1080p、每秒 15 帧，回到 WSS 后请求 720p、每秒 20 帧。通过带有 `127.0.0.1` 证书 SAN 的隔离回环代理时，可加 `--tls-ca <测试根证书路径>` 验证 HTTPS 和 WSS。协议联调不覆盖真实端间 TLS、扩展屏采集、手机解码、系统权限或后台行为。

[返回文档中心](../README.md)
