# RustDesk 客户端与官方管理接口核对清单

> **状态** — DRAFT · 静态核对，尚未发送测试请求<br>
> **对应代码**<br>
> - `rustdesk` 的 `flutter/lib/`、`src/hbbs_http/`、`src/server/connection.rs` 与 `res/*.py`<br>
> - dockers-x Console v0.2.66 的 `crates/server/src/http/router.rs`<br>
> - RD Panel v0.27.0 的 `internal/clientapi/clientapi.go`、`internal/oidc/clientroutes.go`<br>
>
> **维护提示** — 更换客户端、脚本、候选版本或受支持入口时逐项比对方法、请求、响应、权限和副作用。<br>
> **最后验证** — 2026-12-12（本地 f8c0e7424 及两个发布标签）

## 一、如何解读数字

先按使用者分组。客户端连得上和管理员能用脚本管理是两件事。下表统计的是固定路由文件中直接出现的 HTTP 方法和规范化路径，未遍历代理重写、自定义管理接口或全部可选模块。

| 调用方 | 本次枚举 | dockers-x 直接匹配 | RD Panel 直接匹配 |
|---|---:|---:|---:|
| 本地客户端相关入口，含旧 Sciter 专用 1 项和条件录像 1 项 | 36 | 36 | 36 |
| 本地 9 个官方 Python 脚本，49 个路径模板 | 65 | 50 | 7 |

两组重叠 7 项，合计 94 个不同方法与路径组合。所有计数都不代表实测通过数。两个候选的管理后台各有独立接口，路径缺失可能通过适配解决。打洞、中继和控制权限等非 HTTP 协议还须单测。

1. 客户端基线为 [f8c0e7424](https://github.com/rustdesk/rustdesk/commit/f8c0e7424c33d368f6ebae2a379c55099064316f)。按源码回查字符串拼接、URL 替换和动态审计类型。表中仅登记与自建后台直接相关的这批接口，排除公用站点、更新、测试地址和系统 API。
2. 管理脚本按 `requests` 调用逐项核对，变量统一为 `{guid}`，查询参数不计入路径。展开 [管理角色的增删](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/res/admin-roles.py#L259-L266)、[控制角色的两种分派](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/res/control-roles.py#L165-L180) 和[四种审计](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/res/audits.py#L233-L286)。同一方法和路径跨脚本只计一次，表中保留代表行号。
3. 对照 [dockers-x 路由](https://github.com/dockers-x/rustdesk-console/blob/v0.2.66/crates/server/src/http/router.rs#L35-L197)、[RD Panel 客户端路由](https://github.com/bropines/rdpanel/blob/v0.27.0/internal/clientapi/clientapi.go#L174-L225)、[OIDC](https://github.com/bropines/rdpanel/blob/v0.27.0/internal/oidc/clientroutes.go#L49-L54) 和 [挂载点](https://github.com/bropines/rdpanel/blob/v0.27.0/internal/app/server.go#L64-L140)。对于 RD Panel，先补挂载前缀 `/api`。其 [自有管理 API](https://github.com/bropines/rdpanel/blob/v0.27.0/README.md#http-surface) 使用另一路径。
4. 第一轮针对本清单记录「仅路径匹配 / 请求与响应通过 / 业务结果通过 / 不适用且有原因 / 未通过」。每个结果附版本、用例、平台、证据，不能只记录 HTTP 状态。

## 二、客户端 36 项

这 36 项在上述两份候选路由集合中均能找到。以下最后一列是要执行的核对，未宣称任何一项已实测。L 为来源行号。

| 编号 | 方法与路径 | 代表调用处 | 核对内容 |
|---|---|---|---|
| C01 | `GET /api/login-options` | [user_model.dart L243](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/flutter/lib/models/user_model.dart#L243) | 未配置第三方登录时返回数组，核对两代 OIDC 列表解析。 |
| C02 | `POST /api/login` | [user_model.dart L195](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/flutter/lib/models/user_model.dart#L195) | 分别验证成功、邮件挑战、TOTP 挑战、失败提示。 |
| C03 | `POST /api/currentUser` | [user_model.dart L73](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/flutter/lib/models/user_model.dart#L73) | 返回用户对象。核对状态刷新、禁用、过期及 400 / 401 行为。 |
| C04 | `POST /api/logout` | [user_model.dart L177](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/flutter/lib/models/user_model.dart#L177) | 退出后原授权失效，其他会话按范围保留。 |
| C05 | `POST /api/oidc/auth` | [account.rs L175](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/src/hbbs_http/account.rs#L175) | 独立校对发起、浏览器返回、取消。 |
| C06 | `GET /api/oidc/auth-query` | [account.rs L186](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/src/hbbs_http/account.rs#L186) | 等待、成功、失败、超时均能结束轮询。 |
| C07 | `POST /api/sysinfo` | [sync.rs L222](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/src/hbbs_http/sync.rs#L222) | 纯文本 SYSINFO_UPDATED 或 ID_NOT_FOUND，验证重报。 |
| C08 | `POST /api/sysinfo_ver` | [sync.rs L204](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/src/hbbs_http/sync.rs#L204) | 系统信息版本比较，服务端版本变化后能重报。 |
| C09 | `POST /api/heartbeat` | [sync.rs L250](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/src/hbbs_http/sync.rs#L250) | 检查 modified_at、strategy、sysinfo 和 disconnect 的存在性与类型。 |
| C10 | `POST /api/devices/deploy` | [ui_interface.rs L1160](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/src/ui_interface.rs#L1160) | 显式登记。成功以 JSON 中 result 为 OK 验收。 |
| C11 | `POST /api/devices/cli` | [core_main.rs L631](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/src/core_main.rs#L631) | 已登记设备的归属操作。成功空正文，逐项验证用户、组、地址簿和策略。 |
| C12 | `GET /api/device-group/accessible` | [group_model.dart L105](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/flutter/lib/models/group_model.dart#L105) | 按可见范围分页，核对跨页结果。 |
| C13 | `GET /api/users` | [group_model.dart L161](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/flutter/lib/models/group_model.dart#L161) | 检查客户端查询范围与管理脚本不同，列表无超范围成员。 |
| C14 | `GET /api/peers` | [group_model.dart L226](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/flutter/lib/models/group_model.dart#L226) | 验证 accessible、status、current、pageSize、total 和 data。 |
| C15 | `GET /api/ab` | [ab_model.dart L1010](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/flutter/lib/models/ab_model.dart#L1010) | 旧版读取，核对 data 的嵌套 JSON 及压缩。 |
| C16 | `POST /api/ab` | [ab_model.dart L1064](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/flutter/lib/models/ab_model.dart#L1064) | 旧版整本同步，验证新版共享簿不受影响。 |
| C17 | `POST /api/ab/get` | [ab.tis L650](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/src/ui/ab.tis#L650) | 旧版 Sciter 仅读兼容，单列为历史入口。 |
| C18 | `POST /api/ab/settings` | [ab_model.dart L233](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/flutter/lib/models/ab_model.dart#L233) | 设置加载及旧服 404 处理。 |
| C19 | `POST /api/ab/personal` | [ab_model.dart L265](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/flutter/lib/models/ab_model.dart#L265) | 新模式返回 GUID，404 会触发旧版模式。 |
| C20 | `POST /api/ab/shared/profiles` | [ab_model.dart L297](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/flutter/lib/models/ab_model.dart#L297) | 共享目录及权限分页，撤销后重载。 |
| C21 | `POST /api/ab/peers` | [ab_model.dart L1433](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/flutter/lib/models/ab_model.dart#L1433) | 含 ab 查询参数，读取个人与共享条目。 |
| C22 | `POST /api/ab/tags/{guid}` | [ab_model.dart L1500](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/flutter/lib/models/ab_model.dart#L1500) | 标签、颜色和空列表。 |
| C23 | `POST /api/ab/peer/add/{guid}` | [ab_model.dart L1551](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/flutter/lib/models/ab_model.dart#L1551) | 新增、同 ID 冲突及只读拒绝。 |
| C24 | `PUT /api/ab/peer/update/{guid}` | [ab_model.dart L1584](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/flutter/lib/models/ab_model.dart#L1584) | 部分更新别名、备注、标签，保留未改字段。 |
| C25 | `DELETE /api/ab/peer/{guid}` | [ab_model.dart L1755](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/flutter/lib/models/ab_model.dart#L1755) | 支持请求体，删除条目后纳管设备保留。 |
| C26 | `POST /api/ab/tag/add/{guid}` | [ab_model.dart L1780](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/flutter/lib/models/ab_model.dart#L1780) | 同名标签和颜色往返。 |
| C27 | `PUT /api/ab/tag/rename/{guid}` | [ab_model.dart L1813](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/flutter/lib/models/ab_model.dart#L1813) | 重命名后条目引用一致。 |
| C28 | `PUT /api/ab/tag/update/{guid}` | [ab_model.dart L1837](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/flutter/lib/models/ab_model.dart#L1837) | 修改后另一端刷新可见。 |
| C29 | `DELETE /api/ab/tag/{guid}` | [ab_model.dart L1860](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/flutter/lib/models/ab_model.dart#L1860) | 标签删除后设备仍在簿中。 |
| C30 | `POST /api/audit/conn` | [connection.rs L1630](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/src/server/connection.rs#L1630) | 新建、获准、关闭与补充备注分辨清楚，按事件去重。 |
| C31 | `POST /api/audit/file` | [connection.rs L1635](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/src/server/connection.rs#L1635) | 关联正确连接，批量总数和大小正确。 |
| C32 | `POST /api/audit/alarm` | [connection.rs L1723](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/src/server/connection.rs#L1723) | 绑定设备和事件类别，重试不重复入账。 |
| C33 | `GET /api/audit/conn/active` | [model.dart L1276](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/flutter/lib/models/model.dart#L1276) | 按设备、会话与类型取得相符记录，重连后不串单。 |
| C34 | `PUT /api/audit` | [dialog.dart L1670](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/flutter/lib/common/widgets/dialog.dart#L1670) | 按 GUID 补充结束备注，检查归属与权限。 |
| C35 | `POST /api/switch-grant` | [sync.rs L431](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/src/hbbs_http/sync.rs#L431) | 应答后还要验证配套信令和实际换向结果。 |
| C36 | `POST /api/record` | [record_upload.rs L100](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/src/hbbs_http/record_upload.rs#L100) | 条件入口。当前未见启用写入，不计为录像上传成功。 |

### 1、最容易出现的兼容问题

1. [登录模型](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/flutter/lib/common/hbbs/hbbs.dart#L10-L23) 区分登录成功、邮件与 TOTP。客户端和网页采用各自约定，不能用控制台的统一响应包装替换。OIDC 需分别验证客户端和后台。
2. [地址簿写入](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/flutter/lib/models/ab_model.dart#L2002-L2025) 期望成功为 HTTP 200 且空正文。目录新老模式由部分响应决定。`POST /api/ab/personal` 与脚本的 `GET` 都要保留。用 101 条及两个不同授权范围发现翻页丢失或可见范围错误。
3. [信息上报与心跳](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/src/hbbs_http/sync.rs#L197-L294) 区分空字段、未出现、空字符串与时间戳变化。客户端确认版本只代表处理过数据，不能据此把所有选项标为已生效。对受限字段按版本标注不可下发。
4. [审计上报](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/src/server/connection.rs#L1654-L1667) 每条记录带有独立 `nonce`。同一事件重试只入账一次，不能按会话 ID 去重而丢掉后续事件。[回复处理](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/src/server/connection.rs#L1772-L1811) 要求成功空正文。客户端写入 `/audit/*` 和管理员读取 `/audits/*` 不可混淆。
5. [RD Panel 端点实现](https://github.com/bropines/rdpanel/blob/v0.27.0/internal/clientapi/provisioning.go#L292-L337) 明示换向授权仅应答、录像上传不入库。[本地录像开关](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/src/hbbs_http/record_upload.rs#L19-L26) 默认为关，本次未见开启写入。两项分别验收，不用单条 HTTP 成功作为完工证据。
6. [策略过滤](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/src/hbbs_http/sync.rs#L312-L361) 包含 `ice-servers`、信任设备、服务地址等。[RD Panel 版本说明](https://github.com/bropines/rdpanel/blob/v0.27.0/docs/webrtc.md#L58-L78)也指出，1.5.3 起的客户端会保留本机 ICE 设置。保留客户端限制，使用受支持的本地或部署配置，验证实际传输类型。

## 三、官方管理脚本 65 项

表中「有」仅指核对文件中出现相同方法和路径，「—」表示该范围未见。「空页」也计入 50 个路由匹配，但[处理函数](https://github.com/dockers-x/rustdesk-console/blob/v0.2.66/crates/server/src/http/pro_api.rs#L874-L879) 返回空记录。需接入真实控制台操作日志，不能推断项目完全没有管理审计。

| 编号 | 方法与路径 | 脚本 | dockers-x | RD Panel |
|---|---|---|---|---|
| M01 | `GET /api/users` | [users.py L57](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/res/users.py#L57) | 有 | 有 |
| M02 | `POST /api/users/{guid}/disable` | [users.py L80](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/res/users.py#L80) | 有 | — |
| M03 | `POST /api/users/{guid}/enable` | [users.py L87](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/res/users.py#L87) | 有 | — |
| M04 | `DELETE /api/users/{guid}` | [users.py L94](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/res/users.py#L94) | 有 | — |
| M05 | `POST /api/users` | [users.py L111](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/res/users.py#L111) | 有 | — |
| M06 | `POST /api/users/invite` | [users.py L126](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/res/users.py#L126) | 有 | — |
| M07 | `PUT /api/users/tfa/totp/enforce` | [users.py L138](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/res/users.py#L138) | 有 | — |
| M08 | `PUT /api/users/disable_login_verification` | [users.py L161](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/res/users.py#L161) | 有 | — |
| M09 | `POST /api/users/force-logout` | [users.py L182](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/res/users.py#L182) | 有 | — |
| M10 | `GET /api/user-groups` | [user-groups.py L49](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/res/user-groups.py#L49) | 有 | — |
| M11 | `POST /api/user-groups` | [user-groups.py L82](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/res/user-groups.py#L82) | 有 | — |
| M12 | `PATCH /api/user-groups/{guid}` | [user-groups.py L102](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/res/user-groups.py#L102) | 有 | — |
| M13 | `DELETE /api/user-groups/{guid}` | [user-groups.py L117](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/res/user-groups.py#L117) | 有 | — |
| M14 | `POST /api/user-groups/{guid}` | [user-groups.py L208](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/res/user-groups.py#L208) | 有 | — |
| M15 | `GET /api/device-groups` | [device-groups.py L49](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/res/device-groups.py#L49) | 有 | — |
| M16 | `POST /api/device-groups` | [device-groups.py L80](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/res/device-groups.py#L80) | 有 | — |
| M17 | `PATCH /api/device-groups/{guid}` | [device-groups.py L98](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/res/device-groups.py#L98) | 有 | — |
| M18 | `DELETE /api/device-groups/{guid}` | [device-groups.py L113](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/res/device-groups.py#L113) | 有 | — |
| M19 | `POST /api/device-groups/{guid}` | [device-groups.py L168](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/res/device-groups.py#L168) | 有 | — |
| M20 | `DELETE /api/device-groups/{guid}/devices` | [device-groups.py L179](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/res/device-groups.py#L179) | 有 | — |
| M21 | `GET /api/devices` | [devices.py L42](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/res/devices.py#L42) | 有 | — |
| M22 | `POST /api/devices/{guid}/disable` | [devices.py L89](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/res/devices.py#L89) | 有 | — |
| M23 | `POST /api/devices/{guid}/enable` | [devices.py L96](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/res/devices.py#L96) | 有 | — |
| M24 | `DELETE /api/devices/{guid}` | [devices.py L103](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/res/devices.py#L103) | 有 | — |
| M25 | `POST /api/devices/{guid}/assign` | [devices.py L123](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/res/devices.py#L123) | 有 | — |
| M26 | `GET /api/ab/personal` | [ab.py L13](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/res/ab.py#L13) | 有 | — |
| M27 | `GET /api/ab/shared/profiles` | [ab.py L42](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/res/ab.py#L42) | 有 | — |
| M28 | `GET /api/ab/peers` | [ab.py L94](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/res/ab.py#L94) | 有 | — |
| M29 | `GET /api/ab/tags/{guid}` | [ab.py L117](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/res/ab.py#L117) | 有 | — |
| M30 | `POST /api/ab/peer/add/{guid}` | [ab.py L170](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/res/ab.py#L170) | 有 | 有 |
| M31 | `DELETE /api/ab/peer/{guid}` | [ab.py L181](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/res/ab.py#L181) | 有 | 有 |
| M32 | `PUT /api/ab/peer/update/{guid}` | [ab.py L213](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/res/ab.py#L213) | 有 | 有 |
| M33 | `POST /api/ab/tag/add/{guid}` | [ab.py L287](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/res/ab.py#L287) | 有 | 有 |
| M34 | `PUT /api/ab/tag/update/{guid}` | [ab.py L301](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/res/ab.py#L301) | 有 | 有 |
| M35 | `DELETE /api/ab/tag/{guid}` | [ab.py L312](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/res/ab.py#L312) | 有 | 有 |
| M36 | `POST /api/ab/shared/add` | [ab.py L332](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/res/ab.py#L332) | 有 | — |
| M37 | `PUT /api/ab/shared/update/profile` | [ab.py L361](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/res/ab.py#L361) | 有 | — |
| M38 | `DELETE /api/ab/shared` | [ab.py L372](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/res/ab.py#L372) | 有 | — |
| M39 | `GET /api/ab/rules` | [ab.py L411](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/res/ab.py#L411) | 有 | — |
| M40 | `POST /api/ab/rule` | [ab.py L454](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/res/ab.py#L454) | 有 | — |
| M41 | `PATCH /api/ab/rule` | [ab.py L468](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/res/ab.py#L468) | 有 | — |
| M42 | `DELETE /api/ab/rules` | [ab.py L479](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/res/ab.py#L479) | 有 | — |
| M43 | `GET /api/strategies` | [strategies.py L43](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/res/strategies.py#L43) | 有 | — |
| M44 | `GET /api/strategies/{guid}` | [strategies.py L50](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/res/strategies.py#L50) | 有 | — |
| M45 | `PUT /api/strategies/{guid}/status` | [strategies.py L73](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/res/strategies.py#L73) | 有 | — |
| M46 | `POST /api/strategies/assign` | [strategies.py L214](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/res/strategies.py#L214) | 有 | — |
| M47 | `GET /api/audits/conn` | [audits.py L222](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/res/audits.py#L222) | 有 | — |
| M48 | `GET /api/audits/file` | [audits.py L222](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/res/audits.py#L222) | 有 | — |
| M49 | `GET /api/audits/console` | [audits.py L222](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/res/audits.py#L222) | 空页 | — |
| M50 | `GET /api/audits/alarm` | [audits.py L222](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/res/audits.py#L222) | 有 | — |
| M51 | `GET /api/admin-roles` | [admin-roles.py L120](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/res/admin-roles.py#L120) | — | — |
| M52 | `GET /api/admin-roles/{guid}` | [admin-roles.py L137](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/res/admin-roles.py#L137) | — | — |
| M53 | `POST /api/admin-roles` | [admin-roles.py L213](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/res/admin-roles.py#L213) | — | — |
| M54 | `PUT /api/admin-roles/{guid}` | [admin-roles.py L243](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/res/admin-roles.py#L243) | — | — |
| M55 | `DELETE /api/admin-roles` | [admin-roles.py L250](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/res/admin-roles.py#L250) | — | — |
| M56 | `POST /api/admin-roles/{guid}/users` | [admin-roles.py L259](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/res/admin-roles.py#L259) | — | — |
| M57 | `DELETE /api/admin-roles/{guid}/users` | [admin-roles.py L259](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/res/admin-roles.py#L259) | — | — |
| M58 | `GET /api/control-roles` | [control-roles.py L54](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/res/control-roles.py#L54) | — | — |
| M59 | `GET /api/control-roles/{guid}` | [control-roles.py L73](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/res/control-roles.py#L73) | — | — |
| M60 | `POST /api/control-roles` | [control-roles.py L129](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/res/control-roles.py#L129) | — | — |
| M61 | `PUT /api/control-roles/{guid}` | [control-roles.py L141](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/res/control-roles.py#L141) | — | — |
| M62 | `DELETE /api/control-roles` | [control-roles.py L148](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/res/control-roles.py#L148) | — | — |
| M63 | `PUT /api/control-roles/enable` | [control-roles.py L157](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/res/control-roles.py#L157) | — | — |
| M64 | `DELETE /api/control-roles/users` | [control-roles.py L167](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/res/control-roles.py#L167) | — | — |
| M65 | `POST /api/control-roles/{guid}/users` | [control-roles.py L174](https://github.com/rustdesk/rustdesk/blob/f8c0e7424c33d368f6ebae2a379c55099064316f/res/control-roles.py#L174) | — | — |

## 四、验收顺序

主线按业务而非路径数推进。组、设备、账户、地址簿、策略和审计先完成读写往返。管理角色 7 项和控制角色 8 项需要单独建模，不能拿候选自有的单用户字段代替完整角色关联。

1. 把脚本列表、创建、修改、批量操作、删除和错误返回分开记录。用专用测试数据核对返回类型、GUID、分页、排序、空值、启用状态和重复执行结果。
2. 网页写入后用脚本查询，脚本修改后在原版客户端验证效果。角色、会话、地址簿撤权必须对照不同测试身份。检查脚本退出状态和实际对象一起变化。
3. 对 7 项同名操作，分别验证客户端身份与管理 API 授权范围。客户端页面能看到的条目不可被管理实现无条件放大。控制台自己的配置、构建、监控、导出接口另列，不混入上述 65 项。
4. 每次升级固定客户端、服务端、管理 API、脚本提交和数据库迁移版本。新增方法与字段先更新清单，再回归受影响用例。详见[验证方案](2026-12-12-validation-design.md)及[业务验收表](2026-12-12-pro-parity-design.md)。
