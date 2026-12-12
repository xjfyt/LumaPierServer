# 源码构建与 Windows 分发

> **状态** — CURRENT · 0.1 试用版<br>
> **对应代码** — `Dockerfile`、`deploy/package.sh`、`deploy/install-client.sh`、`web/`<br>
> **维护提示** — 变更锁文件、运行依赖、信令版本、包格式或 CI 时同步验证。<br>
> **最后验证** — 2026-12-13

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

控制台前端在 `web/`，输出至 `resources/admin/`，不直接提交构建产物。独立浏览器远控页面的已构建代码在 `resources/web/`，依赖来源、摘要与许可证见 [VENDOR](../../resources/web/VENDOR.md)。更新这些资源后需重新编译服务端。Linux 为服务端交付平台，Windows 上游兼容性限制见[平台记录](../11-hosts/01-support.md)。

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

`package.sh` 从 Docker 的 builder 阶段取得管理后台，按 Docker 平台选择 [v0.2.68 信令包](https://github.com/dockers-x/rustdesk-server/releases/tag/v0.2.68) 的 amd64 或 arm64v8 归档，校验固化的 SHA-256 与各二进制 ELF 架构。也可以传入与源码版本匹配的 `LP_BINARY`、`LP_SIGNAL_ARCHIVE` 和 `BUILD_REVISION`。未设置 `LP_IMAGE` 时镜像名为 `lumapier-server:local`。仓库根的 Compose 转发至 `deploy/`，使用 `docker compose --env-file deploy/.env up -d --wait` 或直接在部署目录运行。

`offline.sh` 要求应用镜像的完整提交号与当前检出一致，只从该提交提取部署脚本、许可证和安装文档，再导出对应平台应用及数据库镜像。不同提交使用不同的应用标签。部署端按[离线手册](../02-getting-started/02-offline.md)校验，不要把运行目录或用户数据当作分发包。

### 1、持续集成

- [工作区检查](https://github.com/xjfyt/lumapier-server/actions/workflows/lumapier.yml) 在 Linux 和 Windows 分别执行文档、前端与 Rust 测试。Linux 还用一次性 PostgreSQL 运行接口回归。
- [镜像作业](https://github.com/xjfyt/lumapier-server/actions/workflows/lumapier-images.yml) 使用 [GitHub 托管运行器](https://docs.github.com/en/actions/reference/runners/github-hosted-runners) 分开构建 x86_64 和 ARM64。对应 [Docker 多架构构建](https://docs.docker.com/build/ci/github-actions/multi-platform/) 的原生运行器方案。修改构建输入并推送主分支，或在 Actions 里手动启动。
- 每台机器都重新导入归档，验证启动、数据库类型、客户端脚本、隔离邮件与回调接收器、Web 资源、备份与恢复。只有通过的目标才生成可下载包和校验文件，测试制品保留 14 天。日常镜像构建不发布版本，不推送镜像仓库。
- 上游 `build.yml` 用于手动编译独立服务，缺少完整部署所需的信令和数据库镜像。

### 2、单独复核代理样例

在安装了 Nginx、OpenSSL、Python 3 的 Linux 测试机上使用普通账号。保留回环访问，在全新独立实例将端口前缀设为 381，`LP_PUBLIC_API=https://desk.example.org`、`LP_WS_ID=wss://desk.example.org/ws/id`、`LP_WS_RELAY=wss://desk.example.org/ws/relay`，保持其他地址为回环。启动后从仓库根目录运行。

```bash
python3 tools/verify-proxy.py --qa-prefix 381
```

脚本在临时目录生成一次性证书，以本地高端口单独运行 Nginx。连接限定为回环并核对证书域名、控制台、Web 客户端配置、信令和中继的 HTTP 101 响应。无需访问外部 DNS，不修改系统代理。实际配置方式见[同机代理手册](../03-config/02-proxy.md)。

## 三、分发 Windows x64 启动器

在可信 Windows x64 主机按[客户端文档](https://github.com/xjfyt/lumapier/blob/master/docs/06-build/01-windows.md)执行以下命令。

```powershell
pwsh -NoProfile -STA -File ./tools/lumapier-windows/build.ps1 -Package
```

将生成的 `LumaPier-Windows-x64.zip` 与 `.zip.sha256` 两个文件单独复制到服务器可信目录。在服务器部署目录执行 `bash install-client.sh /path/to/trusted-package`。管理台通过只读挂载识别基础包。管理员从欢迎页可分别下载 JSON 或带配置 ZIP。

导出的 ZIP 写入 `profiles/local.json`，仅含 `host`、`relay`、`api` 和 `key`，不嵌入账号和密码。后台校验基础包的摘要、条目和大小。浏览器核对下载摘要。导出后还需核对服务器身份，尤其是非本机使用回环 API 时的转发设置。不要把已预配置的包发布到公共仓库。

原版 RustDesk 运行程序具有上游签名，光渡 WPF 启动器为本地编译、未签名。管理员提供的压缩包摘要只能用于一致性检查，不能替代可靠的来源和发布者核验。自有签名的源码定制是[另一条构建流程](../self-signed-client.zh-CN.md)。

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

## 五、从验收批次创建预发行版

1. 用同一提交运行工作区和双架构镜像检查。记录两次运行的编号、完整提交号和两个外层归档在 GitHub 中的 SHA-256。使用经过验证的 `.github/lumapier-release.json` 格式锁定编号、提交和摘要。
2. 更新中文版本说明、清单与索引，先在主分支跑只读预检。流程会检查构建来源、提交差异、包内清单、内外摘要、两份 Docker 镜像的标签、架构及应用修订号。缺少文件、含额外文件或摘要错误时停止。
3. 仅在取得该版本的发布授权、主分支预检成功后，给已检查的提交推送相同的预发行标签。标签作业再次核验，通过 [GitHub CLI](https://cli.github.com/manual/gh_api) 调用[发布接口](https://docs.github.com/en/rest/releases/releases#create-a-release)创建草稿。待列表中同标签草稿与返回的编号相符，才上传并核对七份附件，最后标为预发行，不设为最新稳定版。
4. 两个离线包和各自校验文件共四份，另有 `RELEASE.zh-CN.md`、`BUILDINFO.json` 和 `SHA256SUMS`。再次核对公开页附件名、字节数和摘要。中断重跑时仅补缺失项。已存在但不同的文件或未完成的上传会使任务停止，需要核对草稿，不能自动覆盖。

创建草稿后，列表可能暂时查不到它。脚本只提交一次创建请求，最多等待 30 秒再判断。若任务仍在此处停止，在 Releases 页面核对草稿标题、标签和提交，再进入对应的 Actions 运行记录选择「Re-run failed jobs」。不要为同一版本移动标签或手工新建第二份草稿。

若制品已过期或运行代码有变化，重新构建和验收。分发页与原生客户端预发行版分别维护，版本标签相同，源码提交各自独立。

[返回文档中心](../README.md)
