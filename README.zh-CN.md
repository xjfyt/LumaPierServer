# LumaPierServer 中文指南

[返回项目首页](README.md) · [文档中心](docs/README.md) · [客户端源码](https://github.com/xjfyt/LumaPier)

## 一、下载与首次部署

LumaPierServer 将身份、设备、连接授权、策略、通讯录和审计放在同一管理台。从 [v0.1.4 发行页](https://github.com/xjfyt/LumaPierServer/releases/tag/v0.1.4)选择 Linux amd64 或 arm64，按[离线部署手册](docs/02-getting-started/02-offline.md)核验包和摘要。先阅读[版本说明](docs/08-progress/09-release-014.md)。从 v0.1.3 升级沿用管理库 298。请先结束会话并备份，先升服务端，再升级客户端。从 beta.11 升级时需先在隔离环境演练管理库 296 至 298 的升级和恢复。首次部署按下列顺序操作。

1. 参照[安装与首次连接](docs/02-getting-started/01-deploy.md)准备镜像、PostgreSQL 和信令组件。
2. 设置[服务地址和 WebSocket](docs/03-config/01-network.md)，打开 `/_admin/`，创建管理员。beta.10 新站默认可选二次验证，beta.9 的首次登录仍按该版提示绑定验证器。
3. 创建成员与设备组，给受控设备指定归属，按[授予和撤销连接权限](docs/04-modules/01-console.md)测试。
4. 从[构建说明](docs/06-build/01-build.md)准备 Windows 启动器基础包，在后台下载含本机服务器配置的版本。先核对公钥和地址，再启动。
5. 启用日常使用前完成一次[独立备份恢复](docs/05-maintenance/01-recovery.md)。

## 二、验证与维护

![LumaPier 控制台，合成示例](docs/assets/overview.png)

按[巡检手册](docs/05-maintenance/02-operations.md)查看健康状态、部署容量和最近一次备份。升级前先记录旧服务版本、镜像、用户数、设备数和审计行数。

[验收清单](docs/08-progress/01-acceptance.md)列出已验证范围与待补能力。现有管理台从开源控制台独立演进，保留[原版中文资料](https://github.com/dockers-x/rustdesk-console/blob/15a73c145a9cadd194c00d6494da66a8bb01adb6/README.zh-CN.md)供排查上游差异。
