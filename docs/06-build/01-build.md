# 源码构建与 Windows 分发

> **状态** — CURRENT · 0.1 试用版<br>
> **对应代码** — `Dockerfile`、`deploy/package.sh`、`deploy/install-client.sh`、`web/`<br>
> **维护提示** — 变更锁文件、运行依赖、信令版本、包格式或 CI 时同步验证。<br>
> **最后验证** — 2026-12-12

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

`bash deploy/package.sh` 从 Docker 的 builder 阶段取得管理后台，下载并核验固定信令包，再生成 `lumapier-server:local`。也可以使用经过验证的本地 Linux amd64 二进制及归档，传入 `LP_BINARY`、`LP_SIGNAL_ARCHIVE` 与 `BUILD_REVISION`。脚本不上传镜像。信令包 SHA-256 由打包脚本固定。仓库根的 Compose 转发至 `deploy/`，使用 `docker compose --env-file deploy/.env up -d --wait` 或直接在部署目录运行。

离线转移时先校验压缩包，再在 Linux 上运行 `docker load -i images.tar.gz`。确认当前主机不存在需要保留的同名镜像，使用新目录中的部署脚本生成独立配置。不要复制运行中的 `.env`、`state/` 或用户数据作为分发包。

## 三、Windows x64

在可信 Windows x64 主机按[客户端文档](https://github.com/xjfyt/lumapier/blob/c0640735cf9efd83924f974d0eda8e614519b7ba/tools/lumapier-windows/README.md)执行以下命令。

```powershell
pwsh -NoProfile -STA -File ./tools/lumapier-windows/build.ps1 -Package
```

将生成的 `LumaPier-Windows-x64.zip` 与 `.zip.sha256` 两个文件单独复制到服务器可信目录。在服务器部署目录执行 `bash install-client.sh /path/to/trusted-package`。管理台通过只读挂载识别基础包。管理员从欢迎页可分别下载 JSON 或带配置 ZIP。

导出的 ZIP 写入 `profiles/local.json`，仅含 `host`、`relay`、`api` 和 `key`，不嵌入账号和密码。后台校验基础包的摘要、条目和大小。浏览器核对下载摘要。导出后还需核对服务器身份，尤其是非本机使用回环 API 时的转发设置。不要把已预配置的包发布到公共仓库。

原版 RustDesk 运行程序具有上游签名，光渡 WPF 启动器为本地编译、未签名。管理员提供的压缩包摘要只能用于一致性检查，不能替代可靠的来源和发布者核验。自有签名的源码定制是[另一条构建流程](../self-signed-client.zh-CN.md)。

[返回文档中心](../README.md)
