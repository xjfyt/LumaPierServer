# 本地运维命令与独立数据库备份

> **状态** — CURRENT · LumaPier 组合部署与上游独立管理服务的适用范围<br>
> **对应代码** — [部署配置](../deploy/compose.yaml)、[启动脚本](../deploy/start.sh)、[运维命令](../crates/server/src/operator_cli.rs)、[远程备份](../crates/server/src/services/remote_backup.rs)<br>
> **维护提示** — 命令参数、配置路径、备份范围或恢复方式改变时复核。<br>
> **最后验证** — 2026-12-13（对照本仓源码与部署脚本，未在生产实例执行）

## 一、先确认部署方式

| 部署方式 | 用什么备份 |
| --- | --- |
| LumaPier 默认 Compose | 管理库为 PostgreSQL 17。维护窗口内由有权限的运维人员在部署目录运行 `bash backup.sh`。恢复时指定一个不存在的新目录，详见[备份、恢复与升级](05-maintenance/01-recovery.md) |
| 独立管理服务使用 SQLite | 第三节制作本地快照，第五节配置加密远程备份 |
| 独立管理服务使用 PostgreSQL、MySQL 或 MariaDB | 使用与数据库配套的 `pg_dump`、`mysqldump` 或 `mariadb-dump`，并另存配置、密钥、文件与录像 |

LumaPier 组合部署中的 `state/signal/db_v2.sqlite3` 是信令索引。管理服务的 `database backup` 只处理独立 SQLite 管理库，不能备份 PostgreSQL 或信令索引。组合镜像发现旧 SQLite 管理库时会停止启动，请保留原库，先处理迁移。

部署脚本会短暂停止管理、信令和中继服务，可能中断现有连接。完成后到「系统设置 > 备份」查看摘要，另行核对归档、校验文件并演练恢复。归档含敏感配置，默认未加密。外部对象存储、挂载的 Windows 基础包等请按[恢复手册](05-maintenance/01-recovery.md)另行保存。

## 二、核对版本与数据库

### 1、查看配置与状态

组合部署中，应用工作目录为 `/app`。在实例的部署目录用以下命令读取运行容器的实际配置和环境变量。单独读取宿主机的 YAML 可能遗漏部署覆盖值。

```sh
docker compose exec -T lumapier ./rustdesk-console version --json
docker compose exec -T lumapier ./rustdesk-console -c ./conf/config.yaml config validate --json
docker compose exec -T lumapier ./rustdesk-console -c ./conf/config.yaml database status --json
```

独立安装时，从管理服务工作目录运行 `rustdesk-console`，按实际位置指定 `-c` 或 `--config`。默认配置文件为 `./conf/config.yaml`，SQLite 管理库路径相对于工作目录，为 `./data/rustdeskapi.db`。

| 命令 | 行为 |
| --- | --- |
| `version` | 显示程序版本、构建提交和支持的数据库架构版本，无需加载配置 |
| `config validate` | 检查 YAML、环境覆盖和本地文件引用。可选文件缺失会警告。不会连接数据库或启动服务 |
| `database status` | 只读检查目标数据库。SQLite 文件不存在时返回 `empty`，不创建文件或父目录 |
| `database migrate` | 创建缺失的表，执行迁移和数据回填。与正常启动共用迁移锁，默认用户组和管理员初始化留给正常启动 |
| `database backup` | 仅为 SQLite 管理库创建一致快照和 JSON 清单，写入新目录 |

### 2、解读结果与迁移

`database status` 中的 `database_type` 表示数据库类型。`state` 可为 `empty`（空）、`current`（当前）、`upgrade_required`（待升级）、`newer_than_binary`（架构较新）或 `invalid`（无效）。只有 `current` 对应 `safe_to_start: true`。若数据库架构高于程序支持的版本，程序会在修改表或账号前拒绝启动。

正常启动会按需执行兼容迁移。独立部署如需手动迁移，请先完成备份并核对目标库，再于维护窗口运行 `rustdesk-console -c ./conf/config.yaml database migrate --json`。该命令可重复执行，`migrated` 表示记录的架构版本是否升级。

上述命令的 `--json` 输出包含 `schema_version: 1`，这是输出格式版本。退出码 0 表示命令成功，1 表示输出失败，2 表示用法错误，3 表示配置无效，4 表示数据库连接、迁移或备份失败，5 表示数据库架构不兼容或元数据无效。`database status` 成功检查到 `empty` 或 `upgrade_required` 时也返回 0，自动化需同时核对 `state`。

## 三、独立 SQLite 管理库的本地备份与恢复

### 1、创建快照

```sh
rustdesk-console -c ./conf/config.yaml database backup --output /backups/console-YYYYMMDD --json
```

将 `YYYYMMDD` 换成实际日期并选择未占用的目录名。`--output` 的父目录须已存在。程序通过 SQLite 的 `VACUUM INTO` 创建一致快照，服务可继续写入。新目录中包含 `rustdeskapi.db` 和 `manifest.json`。清单记录程序版本、快照的数据库架构版本、UTC 创建时间、文件大小和 SHA-256。

Unix 下目录权限为 `0700`、文件权限为 `0600`，更严格的 umask 仍然有效。Windows 下应将备份放在仅授权运维人员可访问的目录。另行保存服务配置、密钥、录像和存储配置。

### 2、验证和恢复

1. 在快照目录比对数据库与清单中的 SHA-256，执行 `sqlite3 -readonly rustdeskapi.db 'PRAGMA integrity_check;'`，确认返回 `ok`。
2. 停止管理服务和其他写入进程。保留原数据库及对应的 `-wal`、`-shm` 和 `-journal` 文件，单独存放以备回退。
3. 将已验证快照恢复到原路径，确认所有者与访问权限。若数据库含加密的 TOTP 数据，还需恢复匹配的密钥。默认位置为 `data/totp.key`，可用 `security.totp-key-file` 指定。
4. 用准备启动的程序和配置执行 `database status`。核对结果后启动服务，验证账号登录、二次验证和地址簿。旧库和旧备份可能含未加密的验证信息，请限制访问。

## 四、账号恢复

普通用户优先使用登录页的「忘记密码」。管理台的邮件重置流程见[用户管理](04-modules/01-console.md)。目录账号的密码由相应目录服务管理。

只有获授权的主机管理员才应在受控环境使用本地恢复命令。先核对实例、管理库、实际账号编号和恢复审批。`reset-admin-pwd` 固定针对本地用户编号 1，`reset-pwd` 针对指定用户，`reset-totp` 用于指定用户的验证器恢复。重置会影响现有会话，操作后请核对登录、验证器状态和审计记录。

密码输入使用受保护的文件或标准输入，避免明文出现在命令行或历史记录。`--password-file` 仅适用于 Unix，只接受用户组及其他用户均无权限的普通文件。`--password-stdin` 需要管道或输入重定向。两种方式接受 4 至 72 字节的单行 UTF-8 输入，保留空格，可带末尾 LF 或 CRLF。该范围是输入格式限制，请遵循部署的密码要求。

## 五、独立 SQLite 管理库的远程备份

### 1、选择目标

在「存储配置」添加 S3 或 WebDAV 配置项，再打开「系统设置 > 备份」，在「自动备份」选择一个或多个目标，设置执行间隔和 age 加密公钥。保存后可在「SQLite 远程备份」点击「立即备份」。最近一次任务状态保存在 `data/remote-backup-status.json`。

录像可以单独选择本地、S3 或 WebDAV。切换只影响新录像，已有录像保留原存储关联。更换存储位置请新建配置项，原配置项可更新名称和凭据。

存储配置默认保存在 `data/storage-profiles.json`，可用 `storage-profiles-file` 指定路径。文件包含凭据，须限制访问。独立 SQLite 快照不含此文件。LumaPier 默认 Compose 的部署归档包含 `state/api` 下的文件，整个归档要按敏感资料保管。

### 2、保留上游 YAML 配置

已有独立部署可继续使用下列 YAML。也可用 `backup-config-file` 指向单独挂载的 YAML 文件，从 `interval-hours` 等字段开始写，省略外层 `backup`。该文件优先于内联备份配置，相对路径以主配置文件所在目录为准。以下均为占位值。

```yaml
backup:
  age-recipient: age1...
  interval-hours: 24
  targets:
    - name: 异地 S3
      storage:
        type: s3
        s3:
          endpoint: https://s3.example.com
          region: us-east-1
          bucket: private-rustdesk-backups
          prefix: console/production
          access-key-id: REPLACE_ME
          secret-access-key: REPLACE_ME
    - name: WebDAV 归档
      storage:
        type: webdav
        webdav:
          url: https://dav.example.com/backups
          prefix: console/production
          username: REPLACE_ME
          password: REPLACE_ME
```

将 `interval-hours` 设为 0 关闭定时备份。启用后首次自动任务随即执行，后续间隔从上一次尝试算起。手动和定时任务共用同一把锁。各目标收到同一份经 age 加密的 ZIP。请使用 HTTPS，限制存储桶或 WebDAV 目录的访问权限，在目标端设置保留期。需要路径式访问的 S3 兼容服务可在 `s3` 下设置 `force-path-style: true`。

### 3、解密并复核

用 `age-keygen -o identity.txt` 在受控环境生成密钥，单独保管私钥。在管理台或 YAML 的 `age-recipient` 中只填写以 `age1` 开头的公钥。配置有效公钥后才能执行远程上传。

从一个成功的目标下载归档后，在私有目录解密。示例文件名请换成实际文件名。

```sh
age --decrypt --identity identity.txt --output console.zip console.zip.age
```

将 ZIP 解压到私有目录，按第三节核对 `manifest.json` 和 `rustdeskapi.db` 并演练恢复。

上游 S6 联合部署另有 `database upload-backup` 命令，用于将已有离线归档加密并上传至所有已配置目标，任何目标失败时返回退出码 4。该命令不负责制作归档。LumaPier 默认 Compose 请遵循第一节的部署备份流程。

[日常巡检](05-maintenance/02-operations.md) · [备份与恢复](05-maintenance/01-recovery.md) · [返回文档中心](README.md) · [上游英文说明](local-maintenance.en.md)
