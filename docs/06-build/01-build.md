# 源码构建与 Windows 分发

> **状态** — CURRENT · 0.1 系列的构建与版本发布<br>
> **对应代码** — [构建环境](../../Dockerfile)、[镜像打包](../../deploy/package.sh)、[镜像工作流](../../.github/workflows/lumapier-images.yml)、[启动器分发](../../deploy/install-client.sh)、[发布预检](../../tools/github-release.py)<br>
> **维护提示** — 变更锁文件、运行依赖、信令版本、包格式、持续集成或发布条件时同步验证。<br>
> **最后验证** — 2026-12-29（核对正式版、预发行版与移动安装恢复断言）

## 一、开发构建

本轮使用 Rust 1.96、Node 24、pnpm 10.34.0。先构建管理台，再编译 Rust，避免嵌入旧资源。命令在仓库根目录执行。

```bash
pnpm --dir web install --frozen-lockfile
pnpm --dir web test
pnpm --dir web build
cargo test --workspace --locked
cargo build --release --locked -p rustdesk-console
pwsh -NoProfile -File tools/check-docs.ps1 -Mode docs:check:strict
```

控制台和网页连接首页在 `web/`，依次输出至 `resources/admin/` 和其子目录 `connect/`，不直接提交构建产物。会话画布、通信组件和经典版位于 `resources/web/`，重建步骤、依赖来源、摘要与许可证见 [VENDOR](../../resources/web/VENDOR.md)。更新这些资源后需重新编译服务端。Linux 为服务端交付平台，Windows 上游兼容性限制见[平台记录](../11-hosts/01-support.md)。

发布包含管理库 298 的服务端前，按[接口约定](../10-developer-api/01-contract.md)单独运行桌面联调，并在隔离的 297 数据副本完成[升级与恢复对账](../05-maintenance/01-recovery.md)。检查离线包的 Nginx 示例含 `/api/desktop/live`。服务端应先于配套桌面客户端切换。

桌面协议 v2 沿用管理库 298。隔离联调需覆盖 v0.1.1 混用、两端 v2 的参数转发、同账号候选限制、跨账号许可与回退通知。另在授权测试机核对 QUIC 直连、限制 UDP 时的 WSS 中转、撤销登录后停止共享和控制中心画质变化。合成消息检查不覆盖真实桌面性能。

## 二、服务端镜像

在 Linux 原生 Docker 引擎、干净 Git 检出目录中执行。建议先为已有同名镜像另设保留标签。需要 Docker、Git、Bash、curl、tar、gzip 与 GNU coreutils。

```bash
set -e
test -z "$(git status --porcelain)"
export BUILD_REVISION="$(git rev-parse HEAD)"
arch=$(docker version --format '{{.Server.Arch}}')
export LP_IMAGE="lumapier-server:${BUILD_REVISION:0:12}-$arch"
bash deploy/package.sh
docker pull postgres:17.10-alpine
bash deploy/offline.sh
(cd release-packages && sha256sum --check "LumaPier-Server-linux-$arch.tar.gz.sha256")
```

`package.sh` 从 Docker 的 builder 阶段取得管理后台。按 Docker 平台选择 [v0.2.68 信令包](https://github.com/dockers-x/rustdesk-server/releases/tag/v0.2.68)的 amd64 或 arm64v8 归档，核对固定的 SHA-256 后提取 `hbbr` 和 `rustdesk-utils`。另用[信令构建脚本](../../deploy/signal/Dockerfile)检出固定版本的源码和子模块，应用[权限限制补丁](../../deploy/signal/denials.patch)，核对路由授权代码摘要，运行授权测试并编译 `hbbs`。打包前核对四份 ELF 文件的架构。

应用镜像在构建时安装 [Debian Bookworm 的 OpenSSL 运行库](https://packages.debian.org/bookworm/arm64/libssl3/filelist)。打包脚本在最终镜像内、禁用网络的情况下分别执行 `hbbs`、`hbbr` 和后台程序的版本命令，检查运行库是否齐全。离线部署直接加载打包后的镜像。

可以传入与源码版本匹配的 `LP_BINARY`、`LP_SIGNAL_ARCHIVE` 和 `BUILD_REVISION`。即使提供前两个文件，仍需单独编译 `hbbs`。未设置 `LP_IMAGE` 时镜像名为 `lumapier-server:local`。仓库根的 Compose 转发至 `deploy/`，使用 `docker compose --env-file deploy/.env up -d --wait` 或直接在部署目录运行。

`offline.sh` 要求应用镜像的完整提交号与当前检出一致，只从该提交提取部署脚本、许可证和安装文档，再导出对应平台应用及数据库镜像。不同提交使用不同的应用标签。部署端按[离线手册](../02-getting-started/02-offline.md)校验，不要把运行目录或用户数据当作分发包。

### 1、持续集成

- [工作区检查](https://github.com/xjfyt/LumaPierServer/actions/workflows/lumapier.yml) 在 Linux 和 Windows 分别执行文档、前端与 Rust 测试。Linux 还用一次性 PostgreSQL 运行接口回归。
- [镜像作业](https://github.com/xjfyt/LumaPierServer/actions/workflows/lumapier-images.yml) 使用 [GitHub 托管运行器](https://docs.github.com/en/actions/reference/runners/github-hosted-runners) 分开构建 x86_64 和 ARM64。对应 [Docker 多架构构建](https://docs.docker.com/build/ci/github-actions/multi-platform/) 的原生运行器方案。修改构建输入并推送主分支，或在 Actions 里手动启动。
- 每台机器都重新导入归档，核对镜像上的完整提交号和 `io.lumapier.hbbs.routing-sha256`，验证启动、数据库类型、客户端脚本、隔离邮件与回调接收器、Web 资源、备份与恢复。各架构作业限时 150 分钟，通过后上传该架构的部署包和校验文件。
- 两个原生作业都通过后，`index` 作业才取回本次运行的两份制品，限时 30 分钟。它生成单独的双架构应用镜像。三种制品均保留 14 天。日常构建不发布版本，不向外部镜像仓库推送。
- 上游 `build.yml` 用于手动编译独立服务，缺少完整部署所需的信令和数据库镜像。

### 2、读取和导入双架构应用镜像

完整离线部署请使用 `LumaPier-Server-linux-amd64` 或 `LumaPier-Server-linux-arm64`。需要在本地核对镜像层、读取版本或按架构提取应用时，才下载 `LumaPier-Server-OCI`。它只含 `LumaPier-Server-linux.oci.tar` 和同名 `.sha256`，不含 PostgreSQL、部署脚本或运行数据。

工作流先用[离线包检查脚本](../../tools/verify-release.py)检查两份部署包。随后在隔离的网络命名空间中，[索引检查脚本](../../tools/verify-index.py)从两份 Docker 归档的 OCI 布局选取应用镜像，使用 Podman 合并到 `lumapier-server:<提交号前12位>`。脚本核对索引摘要后，用 Skopeo 分别回读 `linux/amd64` 和 `linux/arm64`，核对子清单、镜像配置与各层的摘要和大小，确认配置摘要与原部署包一致，平台和完整提交号匹配。缺少 OCI 布局或校验失败时不上传合并归档。

在 Linux 上准备 Bash、GNU coreutils、Python 3 和 Skopeo。确认制品来自目标仓库的成功运行，解开外层 ZIP 后进入文件所在目录。从镜像作业复制完整提交号，执行下列命令查看索引。

```bash
set -euo pipefail
read -r -p '镜像作业的 40 位提交号 > ' revision
[[ $revision =~ ^[0-9a-f]{40}$ ]]
image="lumapier-server:${revision:0:12}"
archive=LumaPier-Server-linux.oci.tar
sha256sum --check "$archive.sha256"
source="oci-archive:$archive:$image"
skopeo inspect --raw "$source" | sha256sum
skopeo inspect --raw "$source" | python3 -m json.tool
```

第一项校验对应整个 tar 文件。后一项摘要应与 `index` 作业日志中的 `OCI index sha256:` 后 64 位相符。确认索引中只有上述两个 Linux 架构。继续在同一个终端中选择目标架构，导入全新的本地 OCI 目录。以下选用 `amd64`，需要 ARM64 时将第一行改为 `arch=arm64`。

```bash
arch=amd64
work=$(mktemp -d)
local_image="oci:$work/app:$image"
skopeo --override-os linux --override-arch "$arch" copy --preserve-digests \
  --dest-oci-accept-uncompressed-layers "$source" "$local_image"
skopeo inspect --raw --config "$local_image" | python3 -m json.tool
printf '本地 OCI 目录 %s\n' "$work/app"
```

核对配置中的 `os`、`architecture` 和 `config.Labels` 中的 `org.opencontainers.image.revision`。导入仅写入上述目录，不会在 Docker 中部署或启动服务。命令参数见 Skopeo 的 [inspect](https://github.com/containers/skopeo/blob/v1.13.3/docs/skopeo-inspect.1.md)、[copy](https://github.com/containers/skopeo/blob/v1.13.3/docs/skopeo-copy.1.md) 和 [OCI 本地传输格式](https://github.com/containers/image/blob/v5.29.2/docs/containers-transports.5.md)。

### 3、单独复核代理样例

在安装了 Nginx、OpenSSL、Python 3 的 Linux 测试机上使用普通账号。保留回环访问，在全新独立实例将端口前缀设为 381，`LP_PUBLIC_API=https://desk.example.org`、`LP_WS_ID=wss://desk.example.org/ws/id`、`LP_WS_RELAY=wss://desk.example.org/ws/relay`，保持其他地址为回环。启动后从仓库根目录运行。

```bash
python3 tools/verify-proxy.py --qa-prefix 381
```

脚本在临时目录生成一次性证书，以本地高端口单独运行 Nginx。连接限定为回环并核对证书域名、控制台、Web 客户端配置、信令和中继的 HTTP 101 响应。无需访问外部 DNS，不修改系统代理。实际配置方式见[同机代理手册](../03-config/02-proxy.md)。

## 三、分发 Windows x64 启动器

在可信 Windows x64 主机按[客户端文档](https://github.com/xjfyt/LumaPier/blob/master/docs/06-build/01-windows.md)执行以下命令。

```powershell
pwsh -NoProfile -STA -File ./tools/lumapier-windows/build.ps1 -Package
```

将生成的 `LumaPier-Windows-x64.zip` 与 `.zip.sha256` 两个文件单独复制到服务器可信目录。在服务器部署目录执行 `bash install-client.sh /path/to/trusted-package`。管理台通过只读挂载识别基础包。完整管理员在「运行总览」的「客户端接入」中可分别下载 JSON 或带配置 ZIP。

导出的 ZIP 写入 `profiles/local.json`，仅含 `host`、`relay`、`api` 和 `key`，不嵌入账号和密码。后台校验基础包的摘要、条目和大小。浏览器核对下载摘要。导出后还需核对服务器身份，尤其是非本机使用回环 API 时的转发设置。不要把已预配置的包发布到公共仓库。

原版 RustDesk 运行程序具有上游签名，LumaPier WPF 启动器为本地编译、未签名。管理员提供的压缩包摘要只能用于一致性检查，不能替代可靠的来源和发布者核验。自有签名的源码定制是[另一条构建流程](../self-signed-client.zh-CN.md)。

## 四、补跑三个需要外部环境的测试

工作区默认跳过三项。运行前确认测试输出中每条用例都有 `1 passed`，仅看命令的退出码可能漏掉过滤条件写错的情况。

1. **OpenLDAP**。在隔离 Linux 环境准备 `slapd`、`slapadd`、`ldapwhoami`、Python 3 和 OpenSSL。Debian 的 MDB 后端是动态模块，使用下列路径。若使用静态编入 MDB 的版本，去掉 `LDAP_TEST_MODULE_DIR`。脚本只监听回环，使用临时目录、证书和测试用户，退出时清理。

```bash
LDAP_TEST_SCHEMA_DIR=/etc/ldap/schema LDAP_TEST_MODULE_DIR=/usr/lib/ldap \
  bash crates/server/tests/fixtures/ldap.sh
```

2. **Windows 基础包**。先完成第三节的来源及 SHA-256 校验，只读挂载含 ZIP 和摘要的目录到 `/artifacts`。用例检查写入预配后原有条目和配置，不能用已经写入连接信息的包作输入。

```bash
LUMAPIER_TEST_BUNDLE_DIR=/artifacts cargo test --locked -p rustdesk-console \
  http::client_bundle::tests::mounted_windows_release -- --ignored --exact
```

3. **兼容性测试**。如需复查历史 MariaDB 排序规则，在断网临时环境中准备一次性空库。仅向测试进程传入 `RUSTDESK_AUDIT_DEVICES_TEST_DATABASE_URL`，运行后销毁测试库。此用例用临时表验证大小写不同的设备 ID 不会串名。日常部署和镜像验收均使用 PostgreSQL。

```bash
cargo test --locked -p rustdesk-console \
  services::audit_devices::tests::exact_device_ids_survive_case_insensitive_mariadb_collation -- --ignored --exact
```

## 五、从验收批次创建正式版或预发行版

### 1、固定同一提交的构建和检查记录

选择本仓 `main` 分支同一提交的两次成功运行，允许推送或手动触发。所选提交须在待发布提交的历史中。检查[发布清单](../../.github/lumapier-release.json)的 `runs` 只有以下两项。每项的 `id` 是对应运行的正整数编号，`commit` 是相同的 40 位小写提交号。

| 记录 | 必填字段 | 要求 |
|---|---|---|
| `checks` | `id`、`commit` | [工作区检查](../../.github/workflows/lumapier.yml)整体成功 |
| `images` | `id`、`commit`、`artifacts` | [镜像工作流](../../.github/workflows/lumapier-images.yml)整体成功。两个原生作业上传成功后，还要等 `index` 作业结束 |

`images.artifacts` 仅填 `LumaPier-Server-linux-amd64` 和 `LumaPier-Server-linux-arm64`。每个值是 GitHub 外层 ZIP 的 `sha256:` 加 64 位小写十六进制摘要。不要填内部 tar 文件的摘要，也不要把 `LumaPier-Server-OCI` 加入清单。双架构 OCI 归档只通过 Actions 单独分发。

### 2、准备中文版本说明

在 `docs/08-progress/` 中新增中文说明，按[文档约定](../00-doc-rules.md)更新索引。保留历史文件。同一标签应只匹配一份说明。正文须写明完整版本号，至少包含「一、」和「二、」两章。

| 发行渠道 | 清单中的 `version` | 说明文件 |
| --- | --- | --- |
| 正式版 | 三段十进制数字，单个零以外不带前导零，如 `v0.1.3` | 两位序号加 `-release-013.md`。末尾数字取自去掉前缀和点的完整版本号。一级标题中须单独写出完整标签，以防紧凑文件名重名 |
| 预发行版 | 如 `v0.1.0-beta.11` | 两位序号加 `-beta11.md`，沿用既有 beta 编号 |

用 Markdown 直接链接 `https://github.com/xjfyt/LumaPierServer/releases/download/<版本>/<文件名>` 下的六个文件，包含两份部署包 `.tar.gz`、各自的 `.tar.gz.sha256`、`BUILDINFO.json` 和 `SHA256SUMS`。说明本身生成第七个附件 `RELEASE.zh-CN.md`，无需在说明内链接自身。

### 3、先预检再发布

1. 在仓库根目录执行 `python3 -B tools/test_github_release.py` 离线检查规则。仅修改发布工具、相关测试或[发布工作流](../../.github/workflows/lumapier-release.yml)时，主分支作业只做脚本回归，不重新下载历史制品。
2. 将清单和对应说明一起推送到 `main`，或在该分支手动运行「LumaPierServer 版本发布」。确认 `stage` 步骤实际执行，正式版还需确认下一节的升级演练通过。预检检查构建来源、受检查路径的提交差异、两份未过期外层归档的大小和摘要、包内文件清单和内层摘要、应用及数据库镜像的标签和架构、应用提交号与说明链接。
3. 仅在取得该版本发布授权、主分支预检成功后，给已检查的提交推送与 `version` 一致的标签。标签作业重跑回归和预检，通过 [GitHub CLI](https://cli.github.com/manual/gh_api) 调用[发布接口](https://docs.github.com/en/rest/releases/releases#create-a-release)创建草稿。待列表中同标签草稿与返回的编号相符，才上传并核对七份附件，最后按清单版本发布。正式版标为最新版本，预发行版保留 beta 标记，不改变最新正式版。
4. 再次核对公开页附件名、字节数和摘要。`BUILDINFO.json` 的 `revision` 记录发行提交，`runs.images.commit` 记录镜像构建提交，`distribution` 为 `release` 或 `prerelease`。中断重跑时仅补传草稿缺失项。已有文件不一致或上传未完成时先核对草稿，不覆盖已有附件。

创建草稿后，列表可能暂时查不到它。脚本只提交一次创建请求，最多等待 30 秒再判断。若任务仍在此处停止，在 Releases 页面核对草稿标题、标签和提交，再进入对应的 Actions 运行记录选择「Re-run failed jobs」。不要为同一版本移动标签或手工新建第二份草稿。

若制品已过期或运行代码有变化，重新构建和验收。服务端与[桌面客户端](https://github.com/xjfyt/LumaPier/releases)分别核验。两者可使用相同标签，源码提交和附件摘要各自独立。

### 4、在发布前复验管理库与桌面协议

正式版主分支预检完成来源核验后，在同一台临时 Linux amd64 运行机执行[升级演练](../../tools/verify-desktop-upgrade.sh)。程序和 PostgreSQL 镜像来自已校验的离线包。接口仅在本机回环开放，使用一次性数据库和合成设备。标签任务不重复写测试库，发布前应核对同一发行提交的主分支演练记录。

1. 下载 [beta.11 的 amd64 离线包](https://github.com/xjfyt/LumaPierServer/releases/tag/v0.1.0-beta.11)，核对固定的文件摘要、镜像提交和镜像清单。用该版本创建管理库 296，写入合成用户、登录和已归属设备。在备份恢复副本上直接启动待发程序，核对 297 与 298 已各执行一次、原有归属和登录记录保留、偏好及桌面设备没有自动生成，重启后再次对账。
2. 从管理库 297 的[固定提交](https://github.com/xjfyt/LumaPierServer/commit/e21e2fa5f8240b174bc43edc91155b1d6de2ac90)构建控制台，用旧版设备目录测试生成账号、设备、归属、偏好和登录记录，停服后用 `pg_dump` 与 `pg_restore` 建立独立副本。
3. 只在恢复副本上启动待发程序，核对管理库版本、原有记录、桌面设备表、外键和索引。再次启动，确认没有重复迁移或自动登记旧设备。
4. 在另一空库运行[桌面接口联调](../10-developer-api/01-contract.md)，再恢复至独立库并核对四台桌面设备与两个移动安装实例的设备号、归属和偏好。未调用实际键鼠、电源或应用操作。完整容器组的备份、回退和信令身份由双架构镜像作业另行验证。

演练覆盖小规模合成数据。正式站点仍要按自己的库规模、角色和停机窗口完成[备份与恢复](../05-maintenance/01-recovery.md)。变更管理库版本时同步更新脚本的前置版本、迁移结果及重启断言。

[离线部署](../02-getting-started/02-offline.md) · [返回文档中心](../README.md)
