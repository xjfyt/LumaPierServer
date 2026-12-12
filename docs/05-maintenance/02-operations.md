# 日常巡检与容量管理

> **状态** — CURRENT · Linux Compose 与 PostgreSQL 17<br>
> **对应代码** — `deploy/compose.yaml`、`crates/server/src/http/observability.rs`、`crates/server/src/services/diagnostics/storage.rs`、`web/src/pages/DiagnosticsPage.tsx`<br>
> **维护提示** — 端口、挂载点、健康检查、指标含义或告警策略改变后复核示例。<br>
> **最后验证** — 2026-12-13

## 一、接班先看什么

从当前实例的 `deploy/` 目录运行。以下示例均为只读查询，端口用默认前缀 211。另设前缀时替换为该实例的 14 端口。运维人员需要本机 Docker 权限，查看管理台诊断需要完整管理员权限。

```bash
docker compose ps
curl -fsS http://127.0.0.1:21114/health
curl -fsS http://127.0.0.1:21114/metrics |
  grep -E '^rustdesk_console_(db_up|uptime_seconds|peers_online|active_connections_total) '
```

1. 两个容器应为 `healthy`。`/health` 返回 HTTP 200，`status` 和 `database.status` 均为 `ok`。升级后比对 `revision` 与离线包的 `REVISION`。数据库探测失败时会返回 HTTP 503。
2. 观察 `uptime_seconds` 是否持续增加。异常归零时核对发布记录、容器重启次数和宿主机事件。
3. 用测试账号验证一次预期的业务动作，例如登录、查看自己有权访问的设备，再正常退出。基础健康检查通过后仍需单独验证信令、中继和客户端网络。

## 二、读懂管理台的诊断结果

打开「诊断」，点击「运行诊断」。先看数据库和 API 状态，再看 Web 客户端默认值、ID 服务和中继。展开「存储容量」下的「查看各目录的可用空间」。

需要交接时，在本次检查结束后点击「下载脱敏诊断报告」。浏览器本地生成 `lumapier-diagnostics.json`，包含 UTC 时间、检查项状态与耗时、计数和可用的容量数据。未识别的检查和目录只记数量。文件不含地址、路径、原始错误内容和诊断标签，也不会自动上传。分享前仍应核对容量信息是否适合公开。需要故障详情时在有权限的实例上查看页面原文。

| 项目 | 含义 | 下一步 |
| --- | --- | --- |
| PostgreSQL 数据库占用 | [当前数据库的磁盘占用](https://www.postgresql.org/docs/17/functions-admin.html#FUNCTIONS-ADMIN-DBSIZE) | 在数据库主机另查整卷余量、日志和备份 |
| 最少可用空间 | 六个应用目录中已成功测得的最小可用值 | 找到余量最低的目录及对应挂载点 |
| 可用空间预警线 | Compose 默认 1024 MiB，任一应用目录低于此值时显示预警 | 结合录像增速、备份临时空间和保留期调整 |
| 无法获取 | 测量超时、数据库查询失败或目录不可读 | 确认运行账号和挂载状态，再手动复测。未知值不能按零或充足处理 |

目录分别对应 `state/api`、`state/signal`、`state/conf`、`state/record`、`state/uploads`、`state/log`。多个目录可能共用文件系统，请勿相加。数据库原始卷、备份目录和远端对象存储需单独检查。诊断由管理员按需发起，不会自动发送通知。

在部署目录的 `.env` 中设置 `LP_STORAGE_MIN_MIB=4096` 可将预警线改为 4 GiB。取值为无符号整数，0 关闭该项，空值或非法值回到默认值。先运行 `docker compose config --quiet`。调整环境变量需要在维护窗口重新创建应用容器，正在使用的连接可能中断。

```bash
docker compose up -d --no-deps --pull never --wait --wait-timeout 120 lumapier
```

完成后重新运行诊断，确认预警线与预期相符。如果部署使用独立二进制，只有连接 PostgreSQL 并设置 `LUMAPIER_STORAGE_MIN_MIB` 才会返回这组数据。

## 三、核对主机与数据库

```bash
df -hP state/postgres state/api state/signal state/conf state/record state/uploads state/log
df -iP state/postgres state/record state/uploads
if test -d backups; then df -hP backups; fi
docker compose exec -T postgres psql -X -U lumapier -d lumapier -v ON_ERROR_STOP=1 \
  -c 'SELECT current_database(), pg_size_pretty(pg_database_size(current_database()));'
```

当磁盘接近满载时，优先确认录像、上传、数据库、归档各自的增长来源。先准备有空余容量的存储，再按[恢复手册](01-recovery.md)制作并验证备份。不要在已满的文件系统上追加大归档。不要直接删除数据库文件、信令身份、录像索引或尚未验证的唯一副本。

## 四、监控与交接

将健康检查和指标限定在受信的本机或管理网络。指标是即时值，包括以 `_total` 结尾的行数。删除、清理和恢复都可能让数值下降。`/metrics` 在统计失败时也可能返回 HTTP 200，应同时检查 `rustdesk_console_db_up`、`/health` 和采集状态。

| 观察项 | 判断与行动 |
| --- | --- |
| `rustdesk_console_db_up` | 正常为 1。若为 0，先核对数据库容器和只读查询 |
| `rustdesk_console_peers_online` | 按最近 90 秒上报计算。设备休眠、网络和采集间隔都影响数值 |
| `rustdesk_console_active_connections_total` | 心跳上报的活动连接行数。异常时结合实时连接页和审计时间检查 |
| 最近成功备份 | 在「系统设置 > 备份」刷新，核对完成时间、字节数和后续失败提示，再检查调度退出状态和异地副本 |
| 恢复演练 | 在独立目录、项目名及回环端口执行。记录归档校验、恢复耗时、关键行数、公钥一致性和登录结果 |

交接记录保留时间与时区、完整提交、变化前后指标、处理动作和复核结果。只在私有渠道保管必要的原始日志。公开工单勿附环境文件、完整请求、实名清单、数据库、密钥或归档。

[网络和端口](../03-config/01-network.md) · [升级与恢复](01-recovery.md) · [返回文档中心](../README.md)
