# 光渡 LumaPier Server

[部署指南](docs/02-getting-started/01-deploy.md) · [文档中心](docs/README.md) · [验收和缺口](docs/08-progress/01-acceptance.md) · [Windows 客户端](https://github.com/xjfyt/lumapier) · [License](LICENSE)

光渡面向自托管远程协助。管理台集中维护用户和设备、连接授权、地址簿、策略、审计与下载，客户端保留 RustDesk 原生操作。设备页可切换列表和状态墙，按设备组、系统及在线状态筛选。

**当前为 0.1 试用版。** 管理后台使用 PostgreSQL 17，hbbs 的设备注册索引保留 SQLite。原生客户端已在隔离桌面验证直连、中继和管理员断开。与官方 Pro 的差异按[逐项验收表](docs/08-progress/01-acceptance.md)登记。浏览器远控和跨平台打包请先看[平台状态](docs/11-hosts/01-support.md)。

![光渡设备状态墙，合成示例](docs/assets/devices-wall.png)

## 快速开始

在 Linux x86-64 上准备 Docker Engine、Compose v2、Git、OpenSSL 和 curl。在新目录执行以下命令。

```bash
git clone https://github.com/xjfyt/lumapier-server.git
cd lumapier-server
bash deploy/package.sh
cd deploy
bash prepare.sh
docker compose up -d --wait
curl -fsS http://127.0.0.1:21114/health
```

打开 [本机管理台](http://127.0.0.1:21114/_admin/) 创建首位管理员并绑定验证器。默认仅监听本机。远端部署请先阅读[端口、转发和 HTTPS 配置](docs/03-config/01-network.md)，再设置对外地址。需要分发预配置客户端时，参阅[Windows 包和校验](docs/06-build/01-build.md)。

升级前运行 `bash backup.sh`，妥善保管备份和 `.env`。已有服务请遵循[恢复与升级流程](docs/05-maintenance/01-recovery.md)，避免把空数据库当成原有安装。

## 项目来源

本仓基于 [dockers-x/rustdesk-console v0.2.66](https://github.com/dockers-x/rustdesk-console/tree/15a73c145a9cadd194c00d6494da66a8bb01adb6) 保留 Git 历史，配套 [dockers-x/rustdesk-server v0.2.68](https://github.com/dockers-x/rustdesk-server/releases/tag/v0.2.68)。客户端沿用 [RustDesk](https://github.com/rustdesk/rustdesk)，状态墙与运行统计借鉴 [CrossDesk](https://github.com/kunkundi/crossdesk)。各组件的来源与许可见[依赖记录](docs/07-inspired/00-overview.md)和 [Web 资源说明](resources/web/VENDOR.md)。光渡为独立开源项目，与官方商业服务无隶属关系。

## English

LumaPier is a self-hosted management console for RustDesk clients. It combines PostgreSQL-backed account, device and policy administration with session auditing, a fleet status view and an optional Windows distribution bundle. Start with the commands above on a fresh Linux amd64 host. The default configuration binds all ports to loopback. Create the first administrator at `/_admin/`, enroll TOTP and keep backups private. This preview covers a subset of the commercial feature set.

[Original console documentation](https://github.com/dockers-x/rustdesk-console/blob/15a73c145a9cadd194c00d6494da66a8bb01adb6/README.md) · [中文入口](README.zh-CN.md)
