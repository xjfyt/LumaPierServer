# 网络、端口和配置优先级

> **状态** — CURRENT · 0.1 试用版<br>
> **对应代码** — `deploy/compose.yaml`、`deploy/start.sh`、`conf/config.yaml`、`crates/server/src/config.rs`<br>
> **维护提示** — 增删监听、修改密钥来源、反向代理或存储后修订。<br>
> **最后验证** — 2026-12-22（核对桌面连接路由，原部署验证为 2026-12-13）

## 一、端口

| 默认端口 | 用途 | 绑定 |
| --- | --- | --- |
| 21114/TCP | 控制台、HTTP API、桌面实时通道和内置 Web 客户端 | 固定回环 |
| 21115/TCP | NAT 类型探测 | LP_BIND |
| 21116/TCP 和 UDP | ID 注册和信令 | LP_BIND |
| 21117/TCP | 中继 hbbr | LP_BIND |
| 21118、21119/TCP | WebSocket 信令和中继 | 固定回环 |
| 5432/TCP | PostgreSQL | 仅 Compose 网络 |

`bash prepare.sh desk.example.org 192.0.2.10 211` 展示参数顺序。请替换为实际可达域名和本机地址。默认两者都是 `127.0.0.1`。最后的三个数字为端口前缀，同机多实例需独立目录、镜像版本和不冲突的端口。部署脚本限定前缀 100 到 599。示例域名与地址仅用于文档。

## 二、管理访问

从管理电脑建立 SSH 本机转发，将示例账号和域名换成有权限的服务器。保持连接期间访问本机 `/_admin/`。

```bash
ssh -N -T -o ExitOnForwardFailure=yes \
  -L 127.0.0.1:21114:127.0.0.1:21114 \
  -L 127.0.0.1:21118:127.0.0.1:21118 \
  -L 127.0.0.1:21119:127.0.0.1:21119 operator@desk.example.org
```

多台客户端共用时，使用有效的 HTTPS 反向代理。设置 `.env` 的 `LP_PUBLIC_API` 为完整 API 根地址，如 `https://desk.example.org`，并设置 `LP_WS_ID` 与 `LP_WS_RELAY` 为代理实际提供的两个 WSS 入口。代理须正确转发 WebSocket Upgrade，管理台和首次初始化入口需限制来源。不要在外部网络暴露明文管理连接。修改后使用 `docker compose up -d --wait`，检查「运行总览」中「客户端接入」的地址和重新导出的配置。hbbs 和 hbbr 在同一容器内继续通过回环回查授权。

在受信内网或 VPN 上部署同机代理，请按[HTTPS 和 WSS 操作手册](02-proxy.md)设置域名、三条 WebSocket 路由、受信网段和证书。示例同时包含初始化限制与回退顺序。

LumaPier 桌面版 v0.1.2 通过站点 HTTPS 和同源 WSS 访问 API。把 `/api/desktop/` 下的请求转交给**同一个 API 进程**，其中 `/api/desktop/live` 需允许升级，并原样透传 `Authorization`、`X-LumaPier-Desktop` 和 `X-LumaPier-Catalog`。数据库共享不能同步在线状态。浏览器和原有 hbbs 客户端继续使用各自的端口。

同账号、同一私有 IPv4 子网内的桌面设备可在会话授权后通过临时 UDP 端口建立加密 QUIC 直连。无需在服务器新增公网 UDP 端口或配置路由器端口映射。若设备间存在隔离或禁止 UDP，仍可使用原有 WSS 中转。跨账号协助和与 v0.1.1 混用均走中转。

## 三、部署参数

在部署目录编辑 `.env`，用 `docker compose config --quiet` 检查，再执行 `docker compose up -d --wait`。同名环境变量可能覆盖文件值。命令行中避免打印整份配置。

| 变量 | 初始值或来源 | 修改前要确认 |
| --- | --- | --- |
| `LP_HOST` | 第一个参数，域名或 IPv4 | 其他客户端能解析并连接。不要写协议、路径或端口 |
| `LP_BIND` | 第二个参数，本机 IPv4 | 只影响 15、16 和 17 结尾的端口，选择确实属于本机的地址 |
| `LP_PREFIX` | 第三个参数，默认 211 | 对应 14 至 19 的整组端口空闲。切换后同步客户端和反向代理 |
| `LP_PUBLIC_API` | 回环 HTTP 地址 | 跨主机使用受信 HTTPS，保留站点根路径 |
| `LP_WS_ID`、`LP_WS_RELAY` | 两个回环 WebSocket 地址 | 对外地址与代理对应，HTTPS 页面需使用 WSS |
| `LP_IMAGE` | 源码包默认 `lumapier-server:local`，离线包读取 `image.txt` | 切换时保留旧标签，并核对架构和完整提交号 |
| `COMPOSE_PROJECT_NAME` | 新部署为 `lumapier-前缀`，恢复时独立生成 | 旧实例保持原项目名，避免同时启动两个项目挂载同一份数据 |
| `LP_UID`、`LP_GID` | 准备或恢复时的宿主用户与组号 | 应用容器借此写入挂载目录。旧配置缺省为 0，PostgreSQL 使用自身账号 |
| `LP_STORAGE_MIN_MIB` | 默认 1024，单位 MiB，0 关闭 | [诊断页容量预警](../05-maintenance/02-operations.md)按应用挂载目录逐项测量，数据库卷需要另查 |

服务端镜像按实际平台加载。容器内端口恒定，`LP_PREFIX` 只决定宿主端口和默认下发地址。修改地址后重新导出配置，已分发的文件不会自动变更。

## 四、持久化和优先级

- `prepare.sh` 生成随机 JWT、准入共享值、数据库管理和应用口令。应用使用普通 PostgreSQL 角色 `lumapier`，与数据库管理账号分开。已初始化实例直接改环境文件不会更新数据库内密码。
- `state/conf/config.yaml` 由首次启动复制。环境变量 `RUSTDESK_API_*` 覆盖对应标量。Compose 明确指定 PostgreSQL。直接运行上游二进制和 `docker-compose.legacy.yaml` 保留独立开发用途的 SQLite 默认值。
- Compose 设置 `LUMAPIER_DEPLOYMENT_BACKUP=1`，由应用读取挂载的运行目录中的[备份摘要](../05-maintenance/01-recovery.md)。此开关不配置调度，归档目录始终在应用挂载范围外。
- `state/signal` 中的公钥可供管理员分发。私钥、`state/api`、`state/postgres`、备份和 `.env` 一起保护。下载源包放 `client/`，以只读方式挂载，另行保管。
- 强制登录、加密信令、关闭开放注册和访客是当前部署默认值。旧版设备上报兼容开关适合隔离试用。面对不受信网络时先配置设备部署与审批策略，核对既有客户端可用性，再收紧旧版上报。

## 五、WebClient 设置显示「部署托管」时

在管理台打开「客户端设置」，先看当前选择「服务端持久配置」还是「浏览器本地覆盖」。部署托管的值可以查看、复制，不可在管理台修改。默认 Compose 通常控制以下六项。

| 页面内容 | 调整位置 |
| --- | --- |
| ID 服务、中继服务 | `.env` 的 `LP_HOST` 和 `LP_PREFIX` |
| API | `LP_PUBLIC_API` |
| 两条 WebSocket 地址 | `LP_WS_ID`、`LP_WS_RELAY`。地址有明确值时，网页保留隐藏的通用代理配置 |
| 信令公钥 | 部署挂载的公钥文件。更换身份会影响全部已配置客户端，常规升级请保留原身份 |

1. 需要调整正式地址时，先记录现有配置。按第三节改部署参数，重新创建应用容器并检查 `/health`。单纯重启进程不会更新容器环境。
2. 在使用服务端默认值的浏览器重新打开设置。检查「客户端接入」中的地址和公钥，并[测试 HTTPS 与 WSS](02-proxy.md)。若浏览器仍在使用上次测试地址，先清除本地覆盖。
3. 临时测试可仅保存到当前浏览器，在经典版 `/webclient/index.html` 验证。切换到服务端页签查看设置不会清除本地覆盖，其他设备不受影响。没有可写字段时，服务端保存按钮不可用。

主分支的 `/webclient/` 使用本站客户端账号，连接时只读取部署方提供的信令配置。控制台、经典版和新版网页的登录各自独立。排查时请确认打开的是哪一个入口。

升级时若配置文件已有非空的 `rustdesk.key`，程序优先使用该值。只有实际从环境指定的公钥文件加载时，才按该文件标为托管。旧部署可能曾把公钥写回 YAML，请在变更前与信令公钥核对并留存原配置。程序不会自动覆盖既有内联值。

[返回文档中心](../README.md)
