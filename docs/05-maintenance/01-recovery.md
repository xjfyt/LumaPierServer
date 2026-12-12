# 升级、恢复与排障

> **状态** — CURRENT · 0.1 试用版<br>
> **对应代码** — `deploy/backup.sh`、`deploy/restore.py`、`deploy/init-db.sql`<br>
> **维护提示** — 更换 PostgreSQL 大版本、目录、镜像或升级路径后重做恢复演练。<br>
> **最后验证** — 2026-12-12

## 一、先备份

在正在运行的部署目录执行。需要主机 Docker 权限、对挂载目录的读写权限、Bash、tar、sha256sum，以及足够的本机磁盘空间。备份期间会停止应用，安排维护窗口。

```bash
cd deploy
docker compose ps
bash backup.sh
ls -lh backups
```

脚本校验容器挂载与当前目录一致，停止管理和信令写入，使用 PostgreSQL 容器内的 `pg_dump` 生成自定义格式，检查目录清单后与配置、信令身份、索引、上传、录像、API 密钥目录打包。脚本退出时尝试恢复服务。归档包含敏感信息，权限限制并不等于加密。备份及其 SHA-256 一同加密离线保管。日志、数据库原始数据目录、只读 Windows 基础包、外部对象存储和自定义 Compose 覆盖文件不在归档内。

**使用此处的 PostgreSQL 备份流程。** 上游面向 SQLite 的快照入口不覆盖当前管理主库。不要直接复制运行中的 PostgreSQL 数据目录。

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

记录现有 Git 版本、镜像 ID、信令公钥和数据量。给旧镜像保留本地标签，完成备份。先在独立恢复实例试跑新版本。核对无误后才切换原实例。结构升级失败时，使用原版本镜像配合升级前的备份恢复到新目录，避免旧程序读取已升级表结构。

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

[返回文档中心](../README.md)
