# Linux 双架构离线部署与校验

> **状态** — CURRENT · 全新安装<br>
> **对应代码** — `deploy/offline.sh`、`deploy/prepare.sh`、`deploy/compose.yaml`、`tools/verify-image.sh`<br>
> **维护提示** — 更换架构、数据库、信令包、容器账号或版本标记后重新执行安装与恢复演练。<br>
> **最后验证** — 2026-12-26（核对版本、架构与镜像来源）

## 一、选包与准备

已有部署请先看[升级和回退](../05-maintenance/01-recovery.md)。切换前结束现有会话并备份，先升服务，再分发新版被控端。

在联网电脑上打开 [LumaPierServer 发行页](https://github.com/xjfyt/LumaPierServer/releases)。使用 v0.1.3 时，选择同名正式版的 Linux 离线包 `.tar.gz` 和配套的 `.tar.gz.sha256`，确认两者的版本、架构一致。另取 `BUILDINFO.json` 与 `SHA256SUMS` 核对来源及摘要。`runs.images.commit` 指向镜像构建提交，等于包内 `REVISION`。`revision` 指向发布标签，可能比镜像提交多出校验清单、发布程序和说明。请勿把 GitHub 自动生成的源码归档当作离线镜像。

复核开发版可打开 [GitHub 镜像构建](https://github.com/xjfyt/LumaPierServer/actions/workflows/lumapier-images.yml)。确认源码提交、平台作业和恢复验证都通过。在运行页的 Artifacts 区下载对应目标并解开外层 ZIP。把其中的 `.tar.gz` 及同名 `.sha256` 一起带到目标机器，校验文件应来自可信渠道。

| 目标平台 | Docker 架构 | 离线包名 |
| --- | --- | --- |
| 64 位 Intel、AMD | amd64 | `LumaPier-Server-linux-amd64.tar.gz` |
| 64 位 ARM | arm64 | `LumaPier-Server-linux-arm64.tar.gz` |

在 Linux 主机准备 Docker Engine、带 `--wait` 的 Compose v2、Bash、OpenSSL、tar、gzip、sha256sum 和 curl。恢复还需要 Python 3.12。使用同一名具备 Docker 权限的部署用户。在全新私有目录操作，保留旧站的配置、数据和镜像。若旧站已经使用 `postgres:17.10-alpine`，先核对镜像 ID，必要时给原镜像保留独立标签。

## 二、导入镜像

以下命令从存放两个文件的目录开始。先确认 Docker 引擎确实运行于本机 Linux。归档解压后，`REVISION` 是构建时的完整源码提交，`deploy/image.txt` 是待使用的应用镜像标签。

```bash
set -e
umask 077
arch=$(docker version --format '{{.Server.Arch}}')
name="LumaPier-Server-linux-$arch"
test ! -e "$name"
sha256sum --check "$name.tar.gz.sha256"
tar -xzf "$name.tar.gz"
cd "$name"
cat REVISION deploy/image.txt
sha256sum --check images.tar.gz.sha256
docker load --input images.tar.gz
docker image inspect --format '{{.Os}}/{{.Architecture}} {{.Id}}' "$(cat deploy/image.txt)" postgres:17.10-alpine
```

核对返回的两个平台都与目标主机一致。归档包含管理后台、网页客户端、hbbs、hbbr 和 PostgreSQL 镜像。Windows 基础包单独保管。此包不含任何部署实例的用户、地址簿、信令身份和数据库口令。

## 三、首次启动

首次运行 `prepare.sh` 会根据本机可用 CPU 数下调过高的默认上限。小主机可在准备完成后、首次启动前编辑 `.env`，并检查 Docker 引擎实际可用资源。以下为低负载试用的限额示例。请为宿主机、代理和其他容器保留余量，不要重复定义已有字段。

| 配置项 | 默认上限 | 双核主机试用示例 |
| --- | --- | --- |
| `LP_APP_CPUS`、`LP_DB_CPUS` | 4、2 核，准备时不超过本机核数 | 1.5、0.75 |
| `LP_APP_MEMORY`、`LP_DB_MEMORY` | 2g、1g | 320m、256m |

限额按容器分别生效。用 `docker stats --no-stream` 观察运行负载，检查重启次数和内存余量后再扩大并发。恢复到另一台机器时核对备份中的限额，旧版没有这些字段，可手工补充。已有部署不要再次执行 `prepare.sh`。

```bash
cd deploy
bash prepare.sh
docker compose config --quiet
docker compose up -d --pull never --wait --wait-timeout 120
docker compose ps
curl -fsS http://127.0.0.1:21114/health
```

两项服务都应为 healthy。健康响应的 `revision` 要与 `REVISION` 相同，`status` 和 `database.status` 均为 `ok`。首次访问[本机管理台](http://127.0.0.1:21114/_admin/)创建管理员。主分支新站默认可以跳过二次验证，按需进入「账号安全」启用。beta.9 离线包及已启用强制策略的站点需按提示绑定验证器并重新登录。不要在有人使用的部署上执行自动建号测试。

默认仅绑定回环。准备让其他电脑接入时，请在首次启动前按[网络和配置说明](../03-config/01-network.md)选择可达地址和端口。已在使用的站点只修改必要的地址字段，不要重新生成 `.env`。如需提供 Windows 下载源包，在 `deploy/` 中执行 `bash install-client.sh /path/to/package`，目录内需同时包含受信的 Windows ZIP 和摘要。

## 四、故障与升级

| 现象 | 处理 |
| --- | --- |
| 提示镜像不存在或架构错误 | 检查 Docker 引擎架构、导入的镜像标签、`deploy/image.txt` 和 `.env` 中的 `LP_IMAGE`，避免混用不同架构归档 |
| 端口已占用或项目重名 | 不要关闭陌生服务。给新项目选择未占用的端口前缀，确认 `COMPOSE_PROJECT_NAME` 唯一 |
| 初始目录无写权限 | 用原部署账号核对 `LP_UID`、`LP_GID` 与应用目录所属者。不要递归修改 PostgreSQL 数据目录权限 |
| 管理页可打开，其他主机不能登录 | 检查客户端 API 地址和回环转发。多人使用时按需配置 HTTPS、WSS 和访问范围 |
| 已有业务数据 | 按[备份、恢复和升级手册](../05-maintenance/01-recovery.md)在另一目录验证恢复，再决定切换 |

[日常巡检与容量管理](../05-maintenance/02-operations.md) · [返回文档中心](../README.md)
