# 同机 Nginx 接入 HTTPS 和 WSS

> **状态** — CURRENT · 单机反向代理样例<br>
> **对应代码** — [Nginx 配置样例](../../deploy/nginx.conf.example)、`deploy/compose.yaml`、`crates/server/src/http/static_files.rs`、`crates/server/src/http/observability.rs`、`tools/verify-proxy.py`<br>
> **维护提示** — 更改域名、证书、受信网络、Web 客户端资源或端口后，重做页面、API 与三个 WebSocket 入口的验证。<br>
> **最后验证** — 2026-12-29 核对移动协议请求头。2026-12-21 在 Windows、Nginx 1.31.11 与合成后端核对三条升级路由。2026-12-13 在 Linux、Nginx 1.30.5、独立 PostgreSQL 测试实例与临时本机证书下验证代理

## 一、适用条件

部署主机已运行 LumaPier Compose，Nginx 也在这台主机上。示例使用专用域名、标准 HTTPS 端口和**受信的内网或 VPN**。客户端直接访问 Nginx，站点前面没有别的代理。网络中有多台代理、负载均衡、容器内 Nginx 或多租户时，先按实际网络重新设计来源与端口。样例中的域名和网段只用于文档。

首次初始化请先使用[回环访问](01-network.md)，创建管理员，复查登录和二次验证设置并保留维护通道。此时不向外提供初始化页面。确认有可信证书、正确 DNS、旧配置副本和维护窗口。

| 地址 | Nginx 转交到 | 使用者 |
| --- | --- | --- |
| `https://desk.example.org/_admin/`、`/api/admin` 及子路径 | `127.0.0.1:21114` | 管理网段内有权登录管理台的成员 |
| `https://desk.example.org/webclient/`、`/webclient/ui/`、`/webclient-config/index.js` 和客户端 API | `127.0.0.1:21114` | 已获准的客户端网络，使用客户端账号 |
| `GET /api/client-health` | `127.0.0.1:21114` | 已获准的客户端网络，Windows 启动器登录前检查 API 与数据库状态 |
| `/webclient/viewer.html`、`/webclient/index.html` | `127.0.0.1:21114` | 分别为一次性跳转的会话页和经典版入口 |
| `wss://desk.example.org/api/desktop/live` | `127.0.0.1:21114/api/desktop/live` | LumaPier 桌面在线状态、邀请、直连协商及画面与输入中转 |
| `wss://desk.example.org/ws/id` | `127.0.0.1:21118/` | 浏览器信令 |
| `wss://desk.example.org/ws/relay` | `127.0.0.1:21119/` | 浏览器中继 |
| `/metrics`、`/health`、`/api/server/` 下的节点接口 | 样例返回 HTTP 404 | 主机巡检或节点内部使用 |

使用 hbbs 的旧协议客户端还需访问 21115/TCP、21116/TCP 与 UDP、21117/TCP。反向代理 443 不能替代这些端口。PostgreSQL 保持在 Compose 内网。非默认前缀请逐项替换代理及客户端对应端口。

主分支的网页远控使用同源客户端接口和静态资源。保留样例的 `location /` 转发，不要把 `/webclient/` 下的所有路径重写到同一个首页。首页加载 `/webclient/ui/`，会话页和经典版加载 `/webclient-config/index.js`。客户端网络无需开放 `/_admin/` 或 `/api/admin`。默认 Compose 关闭独立访客功能。若另行启用，管理员生成的邀请链接先加载管理台下的访客页面，仍受管理网段限制。此样例未配置访客中继的 WebSocket 升级，不能作为访客接入方案。

## 二、设置部署参数

在当前实例的 `deploy/.env` 中修改以下键。保留原数据库口令、准入密钥、JWT、项目名和镜像标签。不要在已经初始化的实例重新运行 `prepare.sh`。请将域名和绑定地址替换为实际值，域名需要在客户端所在网络可解析。

```dotenv
LP_HOST=desk.example.org
LP_BIND=192.0.2.10
LP_PREFIX=211
LP_PUBLIC_API=https://desk.example.org
LP_WS_ID=wss://desk.example.org/ws/id
LP_WS_RELAY=wss://desk.example.org/ws/relay
```

API 地址使用站点根地址，不带 `/api`、`/_admin/` 或内部 21114 端口。网页的两个 WSS 地址需分别填写完整路径。桌面版 v0.1.2 至 v0.1.4 从登录站点推导同源的 `/api/desktop/live`，不读取网页的 WSS 配置。浏览器若已手动覆盖本地配置，请在独立浏览器资料中核对新下发值。

## 三、配置代理

1. 复制 [nginx.conf.example](../../deploy/nginx.conf.example) 到管理员维护的独立站点文件。先在副本内修改，勿直接覆盖原有站点。将文件包含在 Nginx 的 `http` 配置块下。
2. 替换域名、证书和私钥路径。证书链包含服务端证书与所需中间证书。客户端需信任签发机构并能核对域名。参考 [Nginx HTTPS 文档](https://nginx.org/en/docs/http/configuring_https_servers.html)。
3. 将 `192.0.2.0/24` 换为客户端网段，两个 `192.0.2.0/28` 同时改为管理网段。管理网段应能访问客户端入口。若需要按组织增加多条 `allow`，放在相应 `deny all` 之前。详见 [Nginx 地址访问规则](https://nginx.org/en/docs/http/ngx_http_access_module.html)。
4. 保留三个 WebSocket 入口的 HTTP/1.1、Upgrade 和 Connection 设置。样例的读取空闲超时设为一小时。依据实际空闲心跳间隔和代理链调整。参见 [Nginx WebSocket 代理](https://nginx.org/en/docs/http/websocket.html)。
5. 示例按直连来源重写转发头，关闭站点访问日志。若要在管理台保留真实客户端地址，仅在确认应用实际看到的代理地址和网络隔离后配置 `state/conf/config.yaml` 的 `gin.trust-proxy`。默认留空时应用记录直连地址，可能是容器网关。不能将整个客户端网段填为受信代理。

已有站点要补上示例中完整的 `location = /api/desktop/live`。该路径和桌面目录必须转给同一 API 进程。原样转发 `Authorization`、`X-LumaPier-Desktop`、`X-LumaPier-Catalog`、`X-LumaPier-Regions`、`X-LumaPier-Atlas`、`X-LumaPier-AVC`、`X-LumaPier-AVC-Recovery`、`X-LumaPier-Tailnet` 和 `X-LumaPier-Feedback`，不要替旧客户端填入版本号，不要添加或删除 `Origin`。不要给 `proxy_pass` 的端口后加斜线，否则路径会被改写。只转发普通 HTTP 的站点可以登录、显示 ID，却无法接收连接。

在维护窗口从部署目录操作。用有权限的账号检查 Nginx 配置，先确认代理配置和 Compose 解析通过。再切换应用及代理。重建应用可能中断现有连接。

```bash
docker compose config --quiet
nginx -t
docker compose up -d --no-deps --pull never --wait --wait-timeout 120 lumapier
nginx -s reload
docker compose ps
curl -fsS http://127.0.0.1:21114/health
```

以上命令假定 Nginx 正在运行且采用系统默认配置路径。使用服务管理器时按实际站点生效方式重载。请单独核对代理的上传体积和超时设置是否适合录像与文件场景。

v0.1.4 的[移动会话](https://github.com/xjfyt/LumaPierServer/blob/v0.1.4/docs/10-developer-api/01-contract.md)还会按需发送 `X-LumaPier-Mobile-Control`、`X-LumaPier-Android-Host`、`X-LumaPier-Display` 和 `X-LumaPier-Mobile-Lan`。仅透传客户端实际发送的头。缺少相应声明时，控制、接听或副屏请求不能建立，局域网直连不可用时仍可使用站点中转。

## 四、验收与回退

从允许访问的客户端网络运行 `curl -i https://desk.example.org/api/client-health`。正常时应收到 HTTP 200、`Cache-Control: no-store` 和 `{"status":"ok","database":{"status":"ok"}}`。HTTP 503 表示数据库探测失败或超时。若收到 404，核对服务端版本及 `location /` 是否保留了原请求路径。不要为启动器开放 `/health` 或 `/metrics`，通过同一代理请求这两个路径均应返回 404。健康检查通过后仍需核对原生信令与中继。

1. 从管理网段用全新浏览器资料打开 `https://desk.example.org/_admin/`。核对站点证书、登录和「客户端接入」中的地址，重新导出客户端配置。既有配置文件不会自动更新。
2. 从客户端网段打开 `https://desk.example.org/webclient/`，用客户端账号登录并刷新设备列表。仅对已获许可的测试设备发起连接。按实际需要确认 ID、经中继连接时的 relay 两个请求都使用 `wss://` 并收到 HTTP 101。握手只能说明协议已切换，仍须核对被控方同意、首帧和会话关闭。
3. 使用两台获准的 LumaPier 桌面测试机登录。确认 `/api/desktop/live` 升级返回 HTTP 101，双方目录均显示在线，从「我的设备」选择另一台电脑，分别验证拒绝与批准。批准后检查首帧、输入和断开。双方升级后在「控制中心」确认可调画质。若只能中转且无法调节，核对两端及服务端版本和版本头转发。快速启动还需两端都发送 `X-LumaPier-Catalog: 1`。若画质可调却看不到已分享的应用，检查该头是否透传、双方是否空闲以及目标端分享许可。可选区域帧另需两端发送 `X-LumaPier-Regions: 1`，核对 `started` 中的 `regions=true`。多区域拼图、垂直滚动复用和手动带宽还需要两端同时发送 `X-LumaPier-Atlas: 1` 并收到 `atlas=true`。Tailscale 同账号候选和接收反馈分别检查 `X-LumaPier-Tailnet: 1` 与 `X-LumaPier-Feedback: 1`，并核对双方 `started` 对应的 `tailnet=true` 和 `feedback=true`。H.264 另需双方发送 `X-LumaPier-AVC: 1`，且 `started` 带有 `avc=true`。此标记不保证已启用硬件编码。若需要丢帧后请求关键帧，两端还需透传 `X-LumaPier-AVC-Recovery: 1` 并收到 `avc_recovery=true`。直连成功后 WSS 仍须保持在线。禁止记录认证头、真实 ID 或画面。
4. 在一台旧协议客户端导入配置，核对 ID、公钥、API、登录与一条授权记录。HTTPS 正常但原生端无法登记时，复核独立的信令 TCP、UDP 和中继端口。
5. 失败时保留本机维护入口，先核对证书链、域名、代理目标、端口和日志时间。如需撤回，恢复成对的站点和环境文件，重新检查并应用，最后从批准的测试机复核。不要用关闭证书校验来代替修复。

2026-12-21 使用临时证书和回环合成后端通过了 `nginx -t`、源码仓内 `tools/verify-proxy.py` 中的 `check_site` 和新增桌面路径的升级、转发头与首条消息检查。此项仅覆盖代理行为。既有隔离试验核验了临时证书下的管理台与内置 Web 页面、下发地址及两条 WSS 握手。新版网页入口到会话页的完整流程仍需在目标网络复测。公网 DNS、真实证书续期、多代理和实际公网连接需另行验收。

[网络和端口](01-network.md) · [日常巡检](../05-maintenance/02-operations.md) · [返回文档中心](../README.md)
