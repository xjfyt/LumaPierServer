# LumaPier 服务端开发约定

默认在主分支 `main` 工作，先核对远端、分支和工作区，保留已有改动。以[文档中心](docs/README.md)及[文档约定](docs/00-doc-rules.md)为入口。若仓库已有 `.codegraph/`，理解代码前优先使用 CodeGraph。

## 一、代码边界

- 路由在 `crates/server/src/http/`，业务逻辑在 `services/`，模型在 `crates/entity/`。新能力优先独立模块，核心路径只做必要接入。Rust 返回错误使用 Result 和 ?，避免在生产路径 unwrap 和 expect。异步代码避免阻塞及跨 await 持锁。
- 按用户、组和资源范围逐项鉴权。个人地址簿和共享条目不能自行赋予连接权限。会话权限只能在协议支持范围内下发，保留被控端确认。
- 部署主库为 PostgreSQL。引入迁移或查询前核对其他后端。涉及备份必须做隔离恢复与对账。禁止将本机地址、真实设备、登录信息、包内预配、数据库和构建缓存提交到 Git。
- 前端在 `web/`。维护中、英、俄语言、键盘操作和移动布局。构建产物在 `resources/admin/`，通过 Rust 重新编译嵌入。内置 Web 客户端的资源与依赖来源另见 [VENDOR](resources/web/VENDOR.md)。

## 二、验证与协作

从仓库根执行 `pnpm --dir web install --frozen-lockfile`、`pnpm --dir web test`、`pnpm --dir web build`，再执行 `cargo test --workspace --locked`。接口变化用独立空库运行[联调脚本](docs/10-developer-api/01-contract.md)。提交前用 `pwsh -NoProfile -File tools/check-docs.ps1 -Mode docs:check:strict` 和 `git diff --check` 复查范围。

每项工作记录原因、事项、关联、改动、验证和实际参与者。按能力拆分中文提交，标明回归影响和没有覆盖的平台。发布、外部通知和推送按用户当次授权执行。
