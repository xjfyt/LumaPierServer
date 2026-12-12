# 光渡 LumaPier 服务端

[返回项目首页](README.md) · [文档中心](docs/README.md) · [客户端源码](https://github.com/xjfyt/lumapier)

光渡将身份、设备、连接授权、策略、通讯录和审计放在同一管理台。首次部署按下列顺序操作。

1. 参照[安装与首次连接](docs/02-getting-started/01-deploy.md)准备镜像、PostgreSQL 和信令组件。
2. 设置[服务地址和 WebSocket](docs/03-config/01-network.md)，打开 `/_admin/`，创建管理员并启用验证器。
3. 创建成员与设备组，给受控设备指定归属，按[授予和撤销连接权限](docs/04-modules/01-console.md)测试。
4. 从[构建说明](docs/06-build/01-build.md)准备 Windows 原版包，在后台下载含本机服务器配置的版本。先核对公钥和地址，再启动。
5. 启用日常使用前完成一次[独立备份恢复](docs/05-maintenance/01-recovery.md)。

![光渡控制台，合成示例](docs/assets/overview.png)

[验收清单](docs/08-progress/01-acceptance.md)列出已验证范围与待补能力。现有管理台从开源控制台独立演进，保留[原版中文资料](https://github.com/dockers-x/rustdesk-console/blob/15a73c145a9cadd194c00d6494da66a8bb01adb6/README.zh-CN.md)供排查上游差异。
