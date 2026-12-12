# 安装和首次连接

> **状态** — CURRENT · 0.1 试用版<br>
> **对应代码** — `deploy/package.sh`、`deploy/prepare.sh`、`deploy/compose.yaml`<br>
> **维护提示** — 首次初始化、端口或注册条件变化时更新。<br>
> **最后验证** — 2026-12-13

## 一、部署服务

可选择 Linux x86_64（amd64）或 AArch64（arm64）的原生 Docker 环境。已有归档时按[离线部署和校验](02-offline.md)操作，不需要安装 Rust、Node.js 或 Git。下文展示从源码开始的流程。

准备 Docker Engine、带 `--wait` 的 Compose v2、Bash、OpenSSL、curl、Git、tar、od 和 sha256sum。源码构建需要访问 GitHub、镜像源、npm 与 Rust 依赖仓库。在有 Docker 权限的同一账号下执行。不要将新部署指向已有的业务数据库或运行目录。

```bash
git clone https://github.com/xjfyt/lumapier-server.git
cd lumapier-server
bash deploy/package.sh
cd deploy
bash prepare.sh
docker compose up -d --wait --wait-timeout 120
docker compose ps
curl -fsS http://127.0.0.1:21114/health
```

默认只适合本机试用。需要局域网设备接入，在首次执行 `prepare.sh` 时传入客户端能访问的主机名与服务器绑定 IP，参见[网络配置](../03-config/01-network.md)。已生成 `.env` 的目录不要重复初始化。健康返回 `status=ok` 和 `database.status=ok` 后，再在本机打开[管理台](http://127.0.0.1:21114/_admin/)。

## 二、建号和登记

1. 首次进入时设置管理员名与密码。主分支新站默认直接进入概览，二次验证可在「账号安全」中自行启用。使用 beta.9 或站点已要求二次验证时，请按页面提示绑定并重新登录。管理端口只对授权人员开放。
2. 在用户组建立支持团队，在设备组建立目标设备组。创建普通用户，加入支持团队。邀请邮件需要先在设置中配置 SMTP。
3. 比对管理台欢迎区的 ID、中继、API 和公钥。已有 RustDesk 通过网络设置导入，Windows 新用户可下载 [预配置包](../06-build/01-build.md)。每台机器使用回环 API 前，都需要本机转发或本机服务。
4. 在明确授权的被控机器启用注册。光渡默认只启动主控，在启动前勾选「同时注册本机为可连接设备」才会主动登记。若启用了部署审批，请先在后台核准。
5. 从设备页核对新设备的 ID 和主机信息，选择所属用户或设备组。建立支持团队到目标设备组的有向连接授权，用预览确认允许。

## 三、核验首个会话

在主控设备登录普通账号，选择获授权的设备并发起连接。由被控方确认，在活动连接查看会话。结束后检查连接审计。撤销该组规则后，使用没有其他授权的账号再次连接，应被拒绝。若要求立即中止原会话，在后台另行执行断开，并核对关闭事件。

如果本机启动器提示已有 RustDesk 安装或进程，按[客户端指南](https://github.com/xjfyt/lumapier/blob/master/tools/lumapier-windows/README.md)先保存原配置，再使用复制配置串导入的方式。

[返回文档中心](../README.md)
