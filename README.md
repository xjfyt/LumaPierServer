# LumaPierServer 远程协助服务端

[v0.1.4 正式版](https://github.com/xjfyt/LumaPierServer/releases/tag/v0.1.4) · [全部版本](https://github.com/xjfyt/LumaPierServer/releases) · [部署指南](docs/02-getting-started/01-deploy.md) · [文档中心](docs/README.md) · [验收和缺口](docs/08-progress/01-acceptance.md) · [各平台客户端](https://github.com/xjfyt/LumaPier) · [开源许可](LICENSE)

## 一、项目简介

LumaPierServer 为 LumaPier 提供自托管的远程协助服务。管理台集中维护用户和设备、连接授权、地址簿、策略、审计与下载，客户端保留 RustDesk 原生操作。设备页可切换列表和状态墙，按设备组、系统及在线状态筛选。

**服务端 v0.1.4 配套桌面版 v0.1.4。** 管理后台使用 PostgreSQL 17，hbbs 的设备注册索引保留 SQLite。原生客户端已在隔离桌面验证直连、中继和管理员断开。与官方 Pro 的差异按[逐项验收表](docs/08-progress/01-acceptance.md)登记。浏览器远控和跨平台打包请先看[平台状态](docs/11-hosts/01-support.md)。

[本版说明](docs/08-progress/09-release-014.md)列出手机与 Windows 双向远控、只读副屏、直连条件及升级要求。管理台总览区分当前桌面通道和旧设备统计。网页保留本机输入法，桌面和移动客户端可使用企业单点登录并完成本站二步验证。打开 `/webclient/`，使用客户端账号登录，再输入设备 ID 或选择获准的设备。原入口保留在页脚「经典版」。详见[网页连接步骤](docs/02-getting-started/01-deploy.md)及[本轮回归范围](docs/08-progress/05-current.md)。

![LumaPier 网页远控，浅色模式](docs/assets/web-client.jpg)

## 二、选择部署方式

### 1、使用离线镜像

在 Linux 主机运行 `docker version --format '{{.Server.Arch}}'`，根据结果从[v0.1.4 发行页](https://github.com/xjfyt/LumaPierServer/releases/tag/v0.1.4)下载对应的两份附件。旧版来源见 [v0.1.3 说明](docs/08-progress/08-release-013.md)。先按[离线部署和校验](docs/02-getting-started/02-offline.md)核对摘要与平台。包内含应用、网页、信令、中继、PostgreSQL 镜像和中文手册。

| 主机架构 | 下载归档和同名校验文件 |
| --- | --- |
| amd64，Intel 或 AMD x86_64 | `LumaPier-Server-linux-amd64.tar.gz` 与 `.tar.gz.sha256` |
| arm64，64 位 ARM | `LumaPier-Server-linux-arm64.tar.gz` 与 `.tar.gz.sha256` |

### 2、从源码构建

在 Linux amd64 或 arm64 主机准备 Docker Engine、Compose v2、Git、OpenSSL 和 curl。在新目录执行以下命令。

```bash
git clone https://github.com/xjfyt/LumaPierServer.git
cd LumaPierServer
bash deploy/package.sh
cd deploy
bash prepare.sh
docker compose up -d --wait
curl -fsS http://127.0.0.1:21114/health
```

## 三、接入和日常使用

打开[本机管理台](http://127.0.0.1:21114/_admin/)创建首位管理员。新站默认可以用账号和密码登录，二次验证可在「账号安全」中启用。从 beta.9 升级时保留既有验证策略。管理台默认仅监听本机。远端部署请先阅读[端口和转发](docs/03-config/01-network.md)及[反向代理、HTTPS 和 WSS](docs/03-config/02-proxy.md)，再设置对外地址。

**以下三步适用于原有 hbbs 客户端。** 桌面版 v0.1.4 使用独立的设备登记和实时通道。其 Windows 免安装包不能作为管理台分发预配置包的基础包。

1. 建立用户、用户组和设备组，在设备详情确认归属。按[使用手册](docs/04-modules/01-console.md)区分后台管理、连接权限和会话中的控制限制。
2. 客户端选择[对应平台版本](https://github.com/xjfyt/LumaPier/releases)。要通过管理台分发预配置 Windows 包，请挂载[带启动器的基础包](docs/06-build/01-build.md)。
3. 先测试一台已获同意的设备。完成连接后，核对策略回报、连接审计、文件审计和撤权效果。

**桌面版 v0.1.4**　先结束会话、备份并演练管理库 298 的升级恢复。升级本站后，再让主控和被控完全退出旧程序并换用新版。Windows 需从托盘选择「退出」。Windows 和 macOS 默认保持登录，支持续期的桌面会话在使用时自动续期，连续 30 天未使用需重新登录。管理员的管理台会话仍最多 12 小时。若使用管理台网页授权，客户端受原浏览器会话时限约束。详见[登录方式与撤销](docs/03-config/03-sign-in.md)及[Mac 被控权限](docs/11-hosts/01-support.md)。

**手机和电脑**　使用支持移动会话的客户端登录同一站点和账号。Android、iOS 可向 Windows 请求观看、操作或只读副屏。Windows 只能邀请已主动开启接听的 Android。每次均需对端同意。请先确认[平台支持范围](docs/11-hosts/01-support.md)和[代理头部](docs/03-config/02-proxy.md)。

桌面版快速启动使用目标电脑主动分享的应用。首次由目标用户勾选，后续在同账号控制会话收到首帧后请求启动。授权可在目标端安全设置撤销。双方空闲时可经站点逐个传输文件或发出电源请求，由目标用户手动批准。请先核对[平台和操作限制](docs/11-hosts/01-support.md)。管理台页面和设备视图切换增加短暂淡入，自动刷新不重复播放。

主分支的原生客户端可通过浏览器确认登录，也可选择已绑定的企业账号。管理员请先阅读[网页授权与 OIDC 接入](docs/03-config/03-sign-in.md)。浏览器远控时需要在本机切换中英文，请参阅[本机输入法用法](docs/02-getting-started/01-deploy.md)。

## 四、备份和升级

升级前在部署目录运行 `bash backup.sh`，它会短暂停止应用、信令和中继。妥善保管备份和 `.env`。用独立目录演练[恢复、升级和回退](docs/05-maintenance/01-recovery.md)，在[日常巡检](docs/05-maintenance/02-operations.md)中核对容量、备份状态和服务健康。

## 五、项目来源

本仓基于 [dockers-x/rustdesk-console v0.2.66](https://github.com/dockers-x/rustdesk-console/tree/15a73c145a9cadd194c00d6494da66a8bb01adb6) 保留 Git 历史，配套 [dockers-x/rustdesk-server v0.2.68](https://github.com/dockers-x/rustdesk-server/releases/tag/v0.2.68)。客户端沿用 [RustDesk](https://github.com/rustdesk/rustdesk)，状态墙与运行统计借鉴 [CrossDesk](https://github.com/kunkundi/crossdesk)。各组件的来源与许可见[依赖记录](docs/07-inspired/00-overview.md)和 [Web 资源说明](resources/web/VENDOR.md)。LumaPier 为独立开源项目，与官方商业服务无隶属关系。

[上游控制台文档](https://github.com/dockers-x/rustdesk-console/blob/15a73c145a9cadd194c00d6494da66a8bb01adb6/README.md) · [首次部署清单](README.zh-CN.md)
