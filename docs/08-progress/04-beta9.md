# 光渡 LumaPier 服务端 v0.1.0-beta.9

> **状态** — CURRENT · 预发行版说明<br>
> **对应代码** — 镜像、管理台、信令与中继构建提交 `9857ec900535`<br>
> **维护提示** — 在独立环境验收连接和恢复，再决定是否切换已有实例。<br>
> **最后验证** — 2026-12-13

## 一、下载与校验

请按运行 Docker Engine 的 Linux 主机架构选包。每个离线包都包含光渡服务端与 PostgreSQL 17.10 的镜像、Compose 配置、备份恢复工具和中文部署手册。无需登录 GitHub Actions 即可下载。

| 主机 | 离线包 | 校验文件 |
| --- | --- | --- |
| Intel 或 AMD 64 位 | [amd64 离线包](https://github.com/xjfyt/lumapier-server/releases/download/v0.1.0-beta.9/LumaPier-Server-linux-amd64.tar.gz) | [amd64 校验值](https://github.com/xjfyt/lumapier-server/releases/download/v0.1.0-beta.9/LumaPier-Server-linux-amd64.tar.gz.sha256) |
| ARM 64 位 | [arm64 离线包](https://github.com/xjfyt/lumapier-server/releases/download/v0.1.0-beta.9/LumaPier-Server-linux-arm64.tar.gz) | [arm64 校验值](https://github.com/xjfyt/lumapier-server/releases/download/v0.1.0-beta.9/LumaPier-Server-linux-arm64.tar.gz.sha256) |

将对应的两个文件放在同一新目录，先执行以下命令。核对输出为 `OK` 后再解压。

```bash
arch=$(docker version --format '{{.Server.Arch}}')
sha256sum --check "LumaPier-Server-linux-$arch.tar.gz.sha256"
```

[总校验清单](https://github.com/xjfyt/lumapier-server/releases/download/v0.1.0-beta.9/SHA256SUMS)覆盖全部其余附件。[构建记录](https://github.com/xjfyt/lumapier-server/releases/download/v0.1.0-beta.9/BUILDINFO.json)分别记录镜像提交和发布提交。GitHub 自动生成的源码归档不含离线镜像。桌面与移动端请另取[客户端测试包](https://github.com/xjfyt/lumapier/releases/tag/v0.1.0-beta.9)。

## 二、管理台变化

- 用户和设备可以分批移组，提交时复核原组和权限。管理员可查看个人出站授权、可连接设备及合并后的控制限制。
- 地址簿支持跨页挑选设备，显示新增和跳过数量。设备页可追踪策略送达与回报、查看部署记录和关联审计。
- 概览的七日趋势按审计时区统计。导出时重新检查权限和选择范围。系统设置显示存储余量、上一次已校验备份和最近失败阶段。
- 管理台可在本地预览并保存经过筛选的诊断信息。分享前请复核内容。备份操作仍由部署主机执行。

## 三、部署和升级

首次安装跟随[离线部署手册](https://github.com/xjfyt/lumapier-server/blob/v0.1.0-beta.9/docs/02-getting-started/02-offline.md)导入镜像、生成独立配置，在本机或受保护的通道内初始化管理员。需要从管理台分发 Windows 包时，另取客户端的 `LumaPier-Windows-x64.zip` 和同名校验文件，按手册导入。

已有实例先安排维护窗口，保存旧镜像、客户端包和自定义配置。执行备份并在新目录中试恢复，核对公钥、用户、设备、授权及审计再切换。回退使用旧镜像和升级前备份，避免旧程序直接读取升级后的表。具体步骤见[升级、恢复与排障](https://github.com/xjfyt/lumapier-server/blob/v0.1.0-beta.9/docs/05-maintenance/01-recovery.md)。

## 四、验收边界

[工作区检查](https://github.com/xjfyt/lumapier-server/actions/runs/49015485022)和[双架构镜像构建](https://github.com/xjfyt/lumapier-server/actions/runs/49015484992)可按提交核对。管理业务使用 PostgreSQL，配套 ID 服务仍用内置 SQLite 保存协议索引。当前不含通用旧业务库迁移工具。

本版用于自托管试用。控制角色目前可限制键鼠、剪贴板和文件传输。多区域故障切换、完整商业版权限矩阵、全部终端的远程会话及长期负载仍待验证。请在[逐项验收](https://github.com/xjfyt/lumapier-server/blob/v0.1.0-beta.9/docs/08-progress/01-acceptance.md)核对所需功能，再做部署决定。
