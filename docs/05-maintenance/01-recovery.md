# 升级、恢复与排障

> **状态** — CURRENT · 0.1 试用版<br>
> **对应代码** — `deploy/backup.sh`、`deploy/restore.py`、`deploy/init-db.sql`<br>
> **维护提示** — 更换 PostgreSQL 大版本、目录、镜像或升级路径后重做恢复演练。<br>
> **最后验证** — 2026-12-19（本轮相关改动，历史验收按原日期）

## 一、先备份

**操作前确认**　切到实例所在的部署目录。核对项目名、数据目录、可用空间、当班联系人和短暂停机窗口。需要主机 Docker 权限、挂载目录读写权限、Bash、GNU tar、GNU coreutils 和 `flock`。使用准备该实例的账号执行。

**影响范围**　备份临时停止管理服务、信令和中继，正在使用的连接可能中断。数据库保持运行。提前通知使用者，确认无人正在升级或恢复。

```bash
cd deploy
docker compose ps
bash backup.sh
ls -lh backups
```

脚本锁定备份目录，核对容器挂载，使用 PostgreSQL 容器内的 `pg_dump` 生成自定义格式。用 `pg_restore --list` 检查目录清单后，连同配置、信令身份、索引、上传、录像和 API 密钥目录打包。归档写完便恢复应用，再生成并复核 SHA-256。同一实例同时只接受一个备份任务。若脚本报告失败，先查服务健康，再核对归档和校验文件。

**完成标志**　脚本成功退出，目录中出现同名的 `.tar.gz`、`.tar.gz.sha256` 文件，`docker compose ps` 显示两个服务均健康。归档包含凭据，默认未加密。将归档及校验文件一起加密离线保管。日志、数据库原始数据目录、只读 Windows 基础包、外部对象存储和自定义 Compose 覆盖文件不在归档内。

### 1、在管理台复核

管理员打开「系统设置 > 备份」，点击「刷新」。时间按配置的时区显示。控制台读取上次归档摘要和失败状态，无法从浏览器下载数据库或启动宿主机备份。

![隔离实例的 PostgreSQL 备份状态和最近一次完成时间](../assets/backup.png)

| 管理台状态 | 含义与处理 |
| --- | --- |
| 上次备份已校验 | 脚本完成时已检查转储清单和归档摘要。再次使用前仍需核验原件并演练恢复 |
| 暂无成功备份记录 | 新部署或新恢复的实例还没有成功记录。恢复目录不会继承旧实例的备份状态 |
| 未启用备份摘要 | 核对是否使用当前部署包的 `compose.yaml` 和 `backup.sh`。外部 PostgreSQL 请查实际运维系统 |
| 无法读取备份摘要 | 检查部署目录 `state/log/deployment-backup.json` 的所有者、读权限和内容是否完整。只保留时间及大小，不手改为成功 |
| 最近一次备份任务未成功完成 | 先执行 `docker compose ps` 核对应用和数据库健康，再按下表处理。上一次已校验归档的时间和大小单独保留 |
| 无法读取备份失败记录 | 核对 `state/log/deployment-backup-failure.json` 是否完整可读，再查调度器中的退出状态 |

![模拟创建归档失败，保留上一次校验时间和字节数](../assets/backup-failure.png)

| 失败阶段 | 恢复前先核对 |
| --- | --- |
| 停止应用、重新启动 | 项目名及健康状态。应用尚未恢复时，核对挂载后执行 `docker compose up -d --wait` |
| 导出数据库 | PostgreSQL 健康、应用角色权限、转储校验和临时目录余量 |
| 创建归档、校验归档摘要 | 源目录是否可读、归档空间和介质。缺少配套校验文件的归档不能用于恢复 |
| 写入摘要、清理 | 检查日志目录与备份目录的所有者、权限和可用空间。保留已生成的归档及校验文件 |

排除问题后在下一次维护窗口重跑脚本。成功后刷新页面，确认失败提示清除、完成时间已更新，再校验实际归档。脚本只在获得备份锁、完成前置检查并进入停机流程后尝试记录失败。锁冲突、主机断电、日志盘不可写或旧版脚本可能没有记录。页面也无法发现后续的归档移动和损坏，请另行监控任务退出状态。上游 SQLite 快照不能备份本部署的 PostgreSQL 管理库。请勿复制正在运行的 PostgreSQL 数据目录。

### 2、安排周期备份

仅在已确认可停机的窗口内安排任务。先手动成功运行一次。以下为 Linux 部署账号的可选 crontab 示例，按主机本地时间每天 03:30 执行。替换为实际绝对路径，并确认非交互环境使用的 Docker 上下文、权限和磁盘空间。不要同时配置多个调度器。

```cron
30 3 * * * cd /srv/lumapier/deploy && /bin/bash backup.sh
```

安排失败通知、异机加密保存和定期恢复演练。脚本不会自动清理旧归档。到达保留期限前需确认另有可恢复副本。

## 二、恢复到新目录

仅处理自己创建、来源可靠并核对过摘要的归档。需要 Python 3.12、Docker 和对应的 PostgreSQL 17.10 镜像。选择不存在的目录。以下命令中的文件名用实际备份替换。

```bash
python3 restore.py backups/lumapier-YYYYMMDDTHHMMSSZ.tar.gz ../restored
cd ../restored
```

恢复程序拒绝覆盖，校验 SHA-256、归档成员和信令数据库，在无网络临时容器里将逻辑备份以普通应用角色单事务导入，核对用户数和设备数后停止。目标使用独立项目名。启动前检查 `.env` 的绑定地址、端口前缀、镜像和外部 API 设置。并行验证使用回环与独立端口，避免两套服务以同一身份对外接入。

```bash
docker compose config --quiet
docker compose up -d --wait --wait-timeout 120
docker compose ps
docker compose exec -T postgres psql -U lumapier -d lumapier -c 'SELECT count(*) FROM users'
```

核对健康状态、用户与设备数量、信令公钥、管理员验证器、授权预览和历史审计。需要下载客户端的实例重新执行 `bash install-client.sh /path/to/trusted-package`。旧安装完整保留到验收结束。失败时更换一个新目录重试，保留出错目录便于排查。

## 三、升级和回退

升级至管理库 296 前，核对连接审计、回执、活跃快照和在线状态表数量，记录默认及各类日志保留设置。先在副本测建索引耗时与磁盘余量，保留升级前备份。核对旧记录的 `audit_instance` 为空、重复启动不改历史、同号新会话互不覆盖。若已启用定时清理，请在维护窗口先暂停、预览含回执的清理量，再决定何时恢复。代码回退无法恢复已删除的记录，旧版本应配合原备份在独立目录恢复。

1. 记录现有 Git 版本、镜像 ID、项目名、信令公钥摘要和关键表行数。在仍然使用旧版的部署目录完成备份。导出当前 Compose 覆盖文件，另存 Windows 基础包及摘要。
2. 给旧镜像保留独立标签，再按[离线安装说明](../02-getting-started/02-offline.md)导入同架构新包。保留新包的 `REVISION` 和 `deploy/image.txt`。不要在原实例目录重新运行 `prepare.sh`。
3. 用新包中的 `restore.py` 读入上一步的备份并指定新目录。恢复程序按当前部署账号重写 `LP_UID` 和 `LP_GID`。检查应用目录写权限，PostgreSQL 自行管理数据目录，不要递归改属主。
4. 在恢复目录的 `.env` 里填入新的 `LP_IMAGE`，将 `LP_HOST`、`LP_BIND` 暂设为 `127.0.0.1`，使用独立前缀，检查已有 API 和 WebSocket 覆盖值。避免测试数据触发外部邮件或回调。先在隔离网络完成验收。
5. 安排切换窗口，停止写入并做最后一次备份。先停止旧应用再让新实例使用原地址，避免同一身份同时在线。若演练后有新增写入，用最终备份重新恢复。核对 `/health` 的提交号、设备公钥摘要、登录、授权、历史记录、信令和中继。
6. 切换失败时停止新项目，保留现场，使用原镜像及升级前备份在另一个目录恢复。旧程序不要直接读取已升级的表。切换后已产生的新写入需先评估差异再回退。

记录以下命令的结果便于对账。只在自己的部署目录操作，备份期间若因主机断电导致恢复启动未执行，可先核对挂载目录再执行 `docker compose up -d --wait`。

```bash
docker compose images
sha256sum state/signal/id_ed25519.pub
docker compose exec -T postgres psql -X -U lumapier -d lumapier -v ON_ERROR_STOP=1 -c \
 'SELECT (SELECT count(*) FROM users) AS users, (SELECT count(*) FROM peers) AS devices,
         (SELECT count(*) FROM audit_conns) AS connections, (SELECT count(*) FROM audit_files) AS files,
         (SELECT count(*) FROM audit_alarms) AS alarms'
```

已有上游 SQLite 业务库需要单独评估迁移、数值主键、用户、密钥和策略一致性。当前工具只支持本版本 PostgreSQL 归档恢复，不提供 SQLite 到 PostgreSQL 的通用迁移。检测到旧管理库时，组合镜像会拒绝直接切换。不要删除旧库来消除提示。

## 四、常见问题

| 现象 | 优先检查 |
| --- | --- |
| 本机页面打不开 | 回环转发、端口占用、`docker compose ps` 和 `/health` |
| 客户端未就绪 | 主控模式是否刻意关闭注册、网络设置、公钥和 ID 端口 |
| 能登录但没有组 | 账号和设备归属、授权方向、设备启用状态以及客户端刷新 |
| 拒绝连接 | 登录状态、用户或设备被禁用、归属、连接预览和被控端确认 |
| 下载包不可用 | 只读挂载目录、完整归档及摘要、服务公钥和客户端地址 |
| Web 页面白屏 | 清理旧版本站点缓存，核对本机资源和 WebSocket 地址 |
| PostgreSQL 不健康 | 初始口令与持久化目录是否成对、磁盘空间、目录权限和健康检查 |

优先看脱敏的状态码。避免直接分享 Compose 完整配置、带参数请求、登录日志和数据库备份。

[日常巡检与容量管理](02-operations.md) · [返回文档中心](../README.md)
