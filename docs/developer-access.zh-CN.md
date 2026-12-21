# 开发者接入

> **状态** — CURRENT · LumaPier 管理台的开发者 API，沿用上游 v0.2.66 的接入方式<br>
> **对应代码** — [密钥与权限](../crates/server/src/services/developer.rs)、[接口路由](../crates/server/src/http/developer.rs)、[管理台示例](../web/src/features/developer/examples.ts)<br>
> **维护提示** — 密钥策略、接口权限、分页或内置 SDK 示例变更时同步核对。<br>
> **最后验证** — 2026-12-21（核对设备查询与只读预检，未验证外部 SDK）

## 一、创建和撤销密钥

1. 在管理台打开「开发者接入 > API 密钥」。为每个工具单独命名，勾选必要权限并选择有效期。只查询设备时只需 `devices:read`。新密钥默认不包含地址簿权限。有效期默认 90 天，最长 365 天。
2. 点击「创建 API 密钥」，立即将完整值保存到受控的密钥管理工具。服务端只保存密钥摘要和展示前缀，关闭提示后无法再次查看完整值。
3. 在「我的密钥」核对前缀、权限、状态和到期时间。工具停用或密钥遗失时，撤销对应密钥。若创建时连接中断，先刷新列表确认结果。

完整管理员和普通成员可以使用开发者入口。受限管理角色的菜单按分配范围显示。开发者接入可独立使用，无需启用[自有签名客户端](self-signed-client.zh-CN.md)。

跨网络调用请使用 HTTPS。不要把密钥放入 URL、客户端应用、浏览器脚本、源码、截图或排障日志。密钥仅用于 `/api/v1`，不能登录 RustDesk、管理密钥、替代管理台会话或登记设备。

## 二、SDK 与示例

打开「开发者接入 > SDK 与示例」，选择语言查看设备查询示例。`RUSTDESK_CONSOLE_URL` 填管理台对外基址，例如 `https://console.example.com`，不要追加 `/api/v1`。通过应用运行环境提供 `RUSTDESK_CONSOLE_API_KEY`。

| 语言 | 管理台列出的安装命令 | 上游项目 |
| --- | --- | --- |
| Rust | `cargo add rustdesk-console-sdk`，示例另需 Tokio | [Rust 源码](https://github.com/lib-x/rustdesk-console-sdk-rs) |
| Go | `go get github.com/lib-x/rustdesk-console-sdk-go@v0.1.0` | [Go 源码](https://github.com/lib-x/rustdesk-console-sdk-go/tree/v0.1.0) |
| Node.js / TypeScript | `npm install github:lib-x/rustdesk-console-sdk-ts#v0.1.0` | [TypeScript 源码](https://github.com/lib-x/rustdesk-console-sdk-ts/tree/v0.1.0) |

三个 SDK 由上游维护。以上是本仓内置示例，TypeScript 示例从 GitHub 安装。接入前请自行核对所选版本与当前实例的接口定义。

## 三、HTTP 接口约定

在「开发者接入 > OpenAPI 接口文档」查看操作、请求体、响应、权限和归属限制，也可从公开的 `GET /api/v1/openapi.json` 下载定义。其余开发者请求使用 `Authorization: Bearer <API_KEY>` 请求头。

| 核对项 | 约定 |
| --- | --- |
| 首次查询 | 持有 `devices:read` 时可请求 `GET /api/v1/devices?page=1&page_size=10` 核对可见设备 |
| 设备编号 | `/api/v1/devices/{id}` 使用列表里的数据库行号 `row_id`。连接设备时使用的 RustDesk ID 对应 `id` |
| 成功 | 单个资源返回 `{"data": ...}`。列表另带 `total`、`page` 和 `page_size`。页码从 1 开始，每页默认 30 条，最多 100 条 |
| 失败 | 检查非 2xx 的 HTTP 状态和 `{"error":{"code":"...","message":"..."}}`。遇到 401 先检查密钥和账号，遇到 403 检查权限范围 |

普通成员可按授权读取自己的资料和自有设备。用户管理、设备修改、设备组操作和读取策略还要求账号当前拥有管理员权限。每次请求都会复查密钥及账号状态。撤销、到期、停用账号、要求改密或撤销管理员身份都会影响后续请求。个人地址簿接口已弃用，持有对应权限的旧工具在兼容期仍能访问。

## 四、设备查找与只读预检

可使用[只读设备 CLI 与本地 MCP](../tools/device-agent/README.md)。命令行仅依赖 Python 3.11+ 标准库，沿用 `RUSTDESK_CONSOLE_URL` 与 `RUSTDESK_CONSOLE_API_KEY`，密钥仅需 `devices:read`。

`GET /api/v1/devices?name=Lab&page=1&page_size=10` 查找别名或主机名恰为 Lab 的可见设备，区分大小写，不展开通配符。名称不能为空或全空白，最长 255 个 UTF-8 字节。可与精确连接编号 `id` 同时使用，两个条件都必须满足。按行号升序分页，`total` 是当前权限范围内的匹配总数。设备变动可能导致跨页重复或漏项，必要时重新查询。

同名时展示候选列表并由使用者选择。请使用站点和设备行号 `row_id` 定位同一条记录，设备删除重建或更换站点后须重新选择。连接编号可能变化。工具应将设备名和别名当作普通文本，不能据此授权。旧版可能忽略 `name`，工具应核对返回字段与名称，不能直接使用第一行。

查询 `GET /api/v1/devices/{id}/preflight` 时填写行号，需 `devices:read`。管理员可读全站，普通成员仅读自有设备。不可见和不存在均返回 404。成功仅表示读取了当前目录快照，不探测设备、不发送控制请求、不创建会话，也不签发连接凭据。

| 返回字段 | 含义 |
| --- | --- |
| `online` | 和列表、详情一致，最近 90 秒内有心跳即为在线。启用状态与可控性另行判断 |
| `relationship` | `owner` 表示属于密钥所有者，`managed` 表示管理员可见的其他账户设备，`unassigned` 表示无归属 |
| `capabilities` | 当前工具仅有 `inventory: true`，`remote_control` 与 `screen_view` 均为 `false` |
| `reason` | 按优先顺序返回 `device_disabled`（禁用）、`device_unreported`（从未上报）、`device_offline`（心跳过期）、`not_owner`（非本人设备）或 `interactive_authorization_required`（使用客户端按要求完成授权） |

原版客户端、管理脚本和管理台使用各自的接口与身份验证，详见[接口范围与隔离验证](10-developer-api/01-contract.md)。

[返回文档中心](README.md) · [上游英文说明](developer-access.en.md)
