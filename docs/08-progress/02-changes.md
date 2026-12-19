# 首轮试用版变更和回归路径

> **状态** — ARCHIVED · 截至 2026-12-12 的首轮实现<br>
> **对应代码** — 相对服务端 `15a73c145a`、客户端 `f8c0e7424`<br>
> **维护提示** — 提交前复核每个已改文件是否直接服务于交付目标。<br>
> **最后验证** — 2026-12-12

## 一、用户可见变化

- 控制台统一光渡标题和欢迎区，增加客户端预配置下载、设备墙与七日趋势。
- 增加命名管理和控制角色、按资源授权、邀请和设备连接预览。修正停用策略、组授权目录、共享簿规则优先级和批量处理。
- 审计支持告警列表、筛选、时区和导出。浏览器 v1 的渲染依赖由本机提供。
- 交付采用 PostgreSQL 管理库和独立信令索引，提供备份恢复、离线镜像和客户端分发脚本。

## 二、服务端已有文件

表中 http 与 services 均相对 `crates/server/src/`。同一行文件共同完成该路径，关闭或缺少可选功能时按原有入口处理。

| 既有文件 | 路径与必要性 |
| --- | --- |
| `http/mod.rs`、`http/router.rs` | 挂接管理、角色、规则、邀请、告警和受限客户端下载接口 |
| `http/admin.rs`、`http/my.rs`、`http/middleware.rs` | 控制管理页面与个人范围，操作名单和数据过滤使用实际角色范围 |
| `http/api.rs` | 原生用户、设备、可访问组和地址簿，修复列表可见性及批量语义 |
| `http/pro_api.rs` | 官方脚本兼容、邀请、身份验证独立重置、分组、设备和审计响应 |
| `http/connection_grant.rs`、`http/security.rs` | 登录与所有者条件、有向授权、预览和运行时一致性 |
| `http/console_audit.rs`、`http/security_audit.rs` | 记录新操作、保留配置与清理范围，避免无关设置清理告警 |
| `http/delegated_admin_tests.rs` | 只增加委派边界回归，覆盖列表与写入范围 |
| `services/mod.rs`、`services/console_roles.rs`、`services/delegated_admin.rs` | 新模块装配、角色合并和范围授权 |
| `services/group.rs`、`services/user.rs`、`services/peer.rs` | 成员和设备查询、归属变化及删除后的授权清理 |
| `services/address_book.rs` | 规则优先级、列表、标签和批量删除一致性 |
| `services/login_security.rs`、`services/mail_templates.rs`、`resources/i18n/{en,ru,zh_CN}.toml` | 邀请、一次性设置口令与验证开关；复用当前 SMTP 路径 |
| `services/audit.rs`、`services/audit_alarm.rs`、`services/console_audit.rs`、`services/login_log.rs` | 筛选与导出共用当前范围和日期，展示实际结束状态 |
| `services/strategy.rs` | 只在取消分配后才继续继承，停用命中项暂停受管 |
| `services/overview.rs` | 欢迎页返回七日聚合，细节位于独立 activity 模块 |
| `support/admin_config.rs`、`conf/config.yaml`、`conf/admin/hello.html` | 调整新安装默认标题、欢迎内容和回退值 |

## 三、管理台、浏览器和部署

以下管理台文件位于 `web/` 或 `web/src/`。新增文件详见同版本 Git 变更。

| 已有文件 | 运行影响 |
| --- | --- |
| `index.html`、`AuthenticatedApp.tsx`、`components/AppShell.tsx`、`lib/adminTitle.ts`、`pages/LoginPage.tsx` | 标题、登录、侧栏和新入口 |
| `components/ConsoleRoleAction.tsx`、`lib/access.ts`、`lib/access.test.ts` | 组合角色、回退和可见操作，与服务端校验配套 |
| `pages/OverviewPage.tsx`、`pages/SystemSettingsPage.tsx` | 配置、下载、趋势和设置导航 |
| `components/PeerInfoDrawer.tsx`、`resource/ResourcePage.tsx`、`resource/registry.tsx`、`resource/types.ts` | 设备详情、选择范围、邀请、墙面、角色和审计列表 |
| `components/FileAuditDetails.tsx`、`resource/AuditControls.tsx`、`pages/ConsoleAuditRetention.tsx` | 文件明细、筛选导出和告警保留预览 |
| `pages/AddressBookPage.tsx` | 多标签交集、无标签和重置 |
| `i18n.ts`、`locales/{addressBook,connectionAudit,consoleAudit,passwordReset,ru}.ts`、`styles.css` | 新文案、语言与移动布局 |
| `resources/web/` 下的 `index.html`、`manifest.json`、`main.dart.js`、`assets/FontManifest.json`、`flutter_service_worker.js`、`js/src/connection.ts`、`js/dist/index.js`、`libs/firebase-*.js` | 内置 v1 改用固定本地渲染资源，移除统计依赖与自动公共服务器测速，保留显式自建入口 |
| `.dockerignore`、`docker-compose.yaml` 和 `.github/workflows/build.yml` | 过滤运行目录与私有配置，默认进入 PostgreSQL 部署，原独立 Compose 保存为 legacy，关闭继承的自动发布 |

## 四、客户端与回归边界

[客户端变更](https://github.com/xjfyt/LumaPier/compare/f8c0e7424c33d368f6ebae2a379c55099064316f...c0640735cf9efd83924f974d0eda8e614519b7ba)新增独立的 Windows 接入工具。已有 README、中文文档、AGENTS、工作流和问题模板变动用于引导分叉仓用户及避免自动触发上游发布。Rust、Flutter、原生协议和子模块引用没有改动。已安装原版的用户可沿用原配置路径。

回归验证分为 Linux 工作区、PostgreSQL 初始化与脚本、管理台、Web 客户端及 Windows 原版运行。结果与局限见[验收记录](01-acceptance.md)。

[返回文档中心](../README.md)
