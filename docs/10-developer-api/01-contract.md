# 接口范围与隔离验证

> **状态** — CURRENT · 0.1 试用版<br>
> **对应代码** — `crates/server/src/http/router.rs`、`http/pro_roles.rs`、`http/client_bundle.rs`、`tools/smoke_*.py`<br>
> **维护提示** — 升级原版应用、管理脚本、身份和权限时重新执行并记录。<br>
> **最后验证** — 2026-12-12

## 一、三组调用方

[立项清单](../09-archive/specs/2026-12-12-api-compatibility-design.md)保留 36 项客户端与 65 项脚本操作的源文件位置。表中“有”和“—”仅适用于当时的上游基线。当前新增的管理角色和控制角色路由由单独模块合并，检查时应同时看分路由。

| 接口 | 鉴权与验证 |
| --- | --- |
| `GET /health` | 公开健康、构建版本和数据库状态，不返回密钥 |
| `GET /api/admin/setup/status` | 首次初始化能力。只允许在新的专用测试库运行初始化脚本 |
| `POST /api/login`、`POST /api/currentUser`、`POST /api/logout` | 遵循原生账号、验证挑战和撤销流程。认证后原版 API 使用 Bearer |
| `/api/users`、`/api/peers`、`/api/device-group/accessible` | 分页与 accessible 查询按访问范围过滤，空结果返回列表 |
| `/api/admin-roles`、`/api/control-roles` | 角色和成员，含 15 个脚本操作。控制角色只接受当前信令可执行的三种限制 |
| `/api/admin/connection-rules/{kind}/{id}` | GET 查询、PUT 变更有向规则，鉴权后处理组和用户引用 |
| `POST /api/admin/connection-grants/preview` | 传 username、device_id，返回 allowed 和 reason。与运行时共用授权判断 |
| `POST /api/server/authorize-connection` | 信令对目标 id 复核。返回 allowed，控制限制非空时附 control_permissions |
| `GET /api/admin/overview` | 活动连接快照、用户和平台总量、近七日 activity，日期按北京时间 |
| `GET /api/admin/client-bundle/status` 与 `GET /api/admin/client-bundle/windows-x64` | 管理员读取可用状态和公开配置，下载响应带 `X-Checksum-SHA256`，禁止缓存 |
| `/api/audits/{conn,file,alarm,console}` | 原版脚本的四类审计。控制台还提供登录日志和 CSV |

管理接口使用当前控制台登录创建的会话。按接口分别检查 HTTP 状态、业务 code 和实际读回。受限角色无法通过隐藏菜单外的直接请求扩大范围。接口示例应从[联调脚本](../../tools/smoke_console.py)阅读，勿将生产会话放到命令行或公开截图。

## 二、重现原版脚本联调

使用一个全新的独立部署目录，端口前缀 251，主库 PostgreSQL。测试机隔离且回环可访问，已克隆受信的 [RustDesk 基线脚本](https://github.com/xjfyt/lumapier/tree/c0640735cf9efd83924f974d0eda8e614519b7ba/res)。测试会创建管理员、合成账号、设备及策略，并在测试组内修改和删除记录。

```bash
python3 -m venv /tmp/lumapier-qa-env
/tmp/lumapier-qa-env/bin/python -m pip install requests
/tmp/lumapier-qa-env/bin/python tools/smoke_console.py --empty-qa-port 25114 --rustdesk-res ../lumapier/res
```

脚本检查回环、高端口和空库状态。仅在已隔离的测试网络，存在名为 `lumapier-qa-mail`、端口 1025、禁止向外投递的收件器时，首次运行附加 `--qa-mail-sink`。默认跳过邀请，完整验证时使用另一个全新实例。原始脚本以进程内入口执行，账号和临时会话不出现在操作系统命令行或结果中。

## 三、证据含义

[操作清单与执行器](../../tools/smoke_operations.py)记录实际方法及归一化路径，逐项核对 M01 至 M65，重复请求按一种计算。另有[组合角色测试](../../tools/smoke_roles.py)检查范围、回滚、独立撤销、告警筛选和 CSV。只传 `--empty-qa-port` 运行最小自建检查，不计官方脚本覆盖。

36 项客户端清单主要用于路由和版本核对。其中一部分经过原生客户端和 Web 真机路径，另一些由 Rust 集成测试或合成请求验证。尚未逐平台完成全 36 项行为回归。账号登录、分组、地址簿、策略、连接审计和浏览器远控的实测结果见[验收记录](../08-progress/01-acceptance.md)。

[返回文档中心](../README.md)
