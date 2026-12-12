# 自有签名客户端

**状态** — CURRENT · 管理台可选功能，客户端加载规则按上游核对版本说明

**对应代码** — `crates/server/src/features/self_signed_client/store.rs`、`web/src/features/self-signed-client/Documentation.tsx`、`deploy/compose.yaml`

**维护提示** — 变更密钥存储、签名格式、客户端版本或打包方式后，复查加载路径和配置生效范围。

**最后验证** — 2026-12-13（核对服务端源码与部署挂载，在隔离浏览器验证管理台渲染和下载）

## 一、确认适用场景

**只需要连接自己的服务器时**，请先在 LumaPier 管理台概览下载 `local.json` 或预配置 Windows ZIP。该 ZIP 保留原版程序，在 `profiles/local.json` 中提供公开连接配置。操作说明见服务端仓库 `docs/06-build/01-build.md`，无需打开自有签名功能。

**自行构建客户端时**，本功能可以生成签名配置和品牌资源。客户端必须在构建时信任相应的验签公钥。官方发布的程序保留内置公钥，无法验证自行签发的配置。管理台不在线编译客户端。

### 1、启用功能

完整管理员打开「系统设置 > 功能模块」，启用「自有签名客户端」。进入同名菜单后，可使用「密钥与签名」「品牌与构建」「预置选项」「下载」和「使用文档」。在「使用文档」选择语言后可点击「下载 Markdown」保留对应版本。

关闭功能会隐藏专属菜单，停止新的签名操作。已经下载的 `custom.txt` 和已构建客户端内的验签公钥仍然有效。变更配置需重新分发，变更信任的公钥还需要重新构建客户端。

### 2、核对客户端版本

本仓 `docs/2026-10-29-self-signed-review.md` 记录了上游签名专项审查。原说明使用客户端提交 `bd9262397208c509ea97af61f0d44621ef25611c` 和 `hbb_common` 提交 `5d52530b636fb296a324260b074780cf559e0093`。第三至第七章涉及的读取器、选项和路径以这两个版本为依据，不能据此推断其他客户端版本已经验收。

## 二、准备独立的签名密钥

配置签名使用 Ed25519，可以在管理台生成或导入。请独立保管配置签名密钥、信令与中继服务的身份密钥、管理服务的 JWT 密钥以及应用签名证书。

### 1、生成与导入

1. 在可信的管理设备上通过 HTTPS 打开「密钥与签名」，点击「一键生成密钥对」。若已有密钥，先备份原文件，再确认是否替换。
2. 生成后服务器保存新密钥对，页面显示验签公钥和指纹，并自动下载一次 `self-signed-client-keypair.json`。仅本次生成响应返回新私钥，响应带有 `Cache-Control: no-store`，页面不将私钥保留在查询缓存中。
3. 确认下载成功，将备份转移到访问受限的加密离线存储。复制「验签公钥（标准 base64）」的完整内容，保留末尾的 `=`，供第四章使用。请勿混用信令服务的公钥。

**下载的 JSON 是未加密的私钥备份。** 它含有 `algorithm`、`public_key`、`private_key` 和 `fingerprint`。不要把它放进同步目录、公开仓库、日志、客户端源码、发布包或构建资源。备份不包含功能开关和预置配置。

后续查询与导入均不回显私钥。每次生成都会替换密钥，下载失败时请按下一节备份服务器上的现有文件。恢复密钥对时，在功能开启后导入 `private_key` 的值和可选的匹配公钥 `public_key`，不要粘贴整个 JSON。

| 材料 | 原始字节长度 | 说明 |
| --- | --- | --- |
| Ed25519 种子 | 32 | 用于确定性派生密钥对，必须保密 |
| libsodium 私钥 | 64 | 前 32 字节为种子，后 32 字节为对应公钥 |
| 验签公钥 | 32 | 供客户端验签，可以分发 |
| 签名 | 64 | 对原始 JSON 字节计算的 Ed25519 签名 |

上述字节使用标准 Base64 表示，保留必要的 `=` 填充。导入 64 字节私钥时，派生公钥必须与后 32 字节一致。OpenSSH、PKCS#8 或 PEM 文本不能作为这种 Base64 直接导入。

### 2、存储位置与恢复

功能开关、下载门户开关、公私钥和已保存的预置配置存放在主配置文件所在目录的 `features/self-signed-client.json`。启动参数 `-c` 或 `--config` 指定主配置路径，相对路径以管理服务的工作目录为准。

| 部署方式 | 对应文件 |
| --- | --- |
| LumaPier 默认 Compose 的宿主机 | 从部署目录查找 `./state/conf/features/self-signed-client.json` |
| LumaPier 默认 Compose 的容器 | `/app/conf/features/self-signed-client.json` |
| 独立管理服务使用 `-c ./conf/config.yaml` | 从进程工作目录查找 `./conf/features/self-signed-client.json` |

**组合部署**请按 `docs/05-maintenance/01-recovery.md` 安排维护窗口，在部署目录运行 `bash backup.sh`。该操作会短暂停止服务，并将 `state/conf` 一并归档。归档默认未加密，需按私钥保管。恢复时指定不存在的新目录，核对恢复后的开关、公钥和指纹。

**独立部署**请先停止管理服务，由有权限的运维人员将完整功能文件备份到加密离线存储。恢复前保留现有文件，再将备份恢复到实际配置目录。Unix 上请保留服务账号所有权，目录权限为 `0700`，文件权限为 `0600`。程序会拒绝宽松权限、符号链接或错误文件类型。不能将配置放入 Web 可访问的目录。

重启后请先比对公钥和指纹，再测试签名。公钥、指纹和 `custom.txt` 都无法恢复私钥。丢失全部备份后需要创建新密钥，重新构建并分发信任新公钥的客户端。

## 三、确认签名配置格式

客户端 `src/common.rs` 中的 `read_custom_client` 按以下顺序读取配置。

1. 从 `custom.txt` 读取标准 Base64 文本并解码。
2. 用读取器内的 `const KEY` 验证附在消息前的 Ed25519 签名。
3. 通过验签后，将原始消息字节解析为 JSON 对象。

文件内容为 `Base64(signature || UTF-8 JSON)`。签名后请勿修改 JSON 的空格、换行或字段顺序。读取器会去掉外层 Base64 文本首尾的空白。

签名配置没有加密，任何拿到文件的人都可以解码。不要放入访问令牌、私钥或密码。以下示例仅展示配置结构，服务器地址与公钥均需替换成自有服务的公开信息。

```json
{
  "app-name": "AcmeDesk",
  "default-settings": {
    "custom-rendezvous-server": "id.example.com:21116",
    "relay-server": "relay.example.com:21117",
    "api-server": "https://console.example.com",
    "key": "YOUR_HBBS_PUBLIC_KEY_BASE64",
    "theme": "dark",
    "enable-webrtc": "Y"
  },
  "override-settings": {
    "enable-file-transfer": "N",
    "hide-server-settings": "Y",
    "display-name": "Acme Support"
  },
  "disable-settings": "N"
}
```

所有选项值都是字符串。不要把 `"Y"` 写成 `true`，或把端口、超时等字符串写成 JSON 数字。读取器接受未知字段时，相应功能仍可能不会生效。

### 1、默认、覆盖与内置选项

客户端选项分类取自 `libs/base/src/config/keys.rs`。

| 分类 | 对应列表 | 示例与边界 |
| --- | --- | --- |
| 会话显示 | `KEYS_DISPLAY_SETTINGS` | `view-only`、`view-style`、`image-quality`、`show-remote-cursor`。 |
| 本地客户端 | `KEYS_LOCAL_SETTINGS` | `theme`、`lang`、`enable-webrtc`、`enable-tcp-punch`、`enable-udp-punch`、`enable-ipv6-punch`、`relay-fallback-delay`。 |
| 被控端和网络 | `KEYS_SETTINGS` | `enable-file-transfer`、`approve-mode`、`custom-rendezvous-server`、`api-server`、`key`、`ice-servers`。 |
| 内置行为 | `KEYS_BUILDIN_SETTINGS` | `display-name`、`avatar`、`hide-server-settings`、`hide-powered-by-me`、`preset-user-name`、`preset-device-group-name`、`preset-strategy-name`。源码中的 `BUILDIN` 是现有拼写。 |

显示、本地和被控端选项各有独立的默认与覆盖表。读取优先级从高到低为覆盖值、用户保存值、默认值。服务端权限仍需独立配置。

内置选项写入同一张 `BUILTIN_SETTINGS` 表，不存在独立的默认表与覆盖表。若两组都给同一个内置选项赋值，后读取的 `override-settings` 值覆盖前者。

`display-name` 和 `avatar` 用于连接请求中的身份展示。首页标志请按第五章设置。`preset-address-book-*`、`preset-device-name`、`preset-device-username`、`preset-note` 属于被控端配置。`preset-user-name`、`preset-device-group-name`、`preset-strategy-name` 属于内置配置。在 LumaPier 服务端，普通系统信息上报不会写入归属、分组、策略或地址簿。请由管理员分配或使用获准的部署流程，并在管理台核对实际结果。

`enable-webrtc`、打洞选项和 `relay-fallback-delay` 在签名配置中可以进入 `LocalConfig` 对应的默认或覆盖表。管理服务的心跳策略只写 `Config`，不能借此把这些本地选项当作动态策略下发。已有本地保存值也可能覆盖 `default-settings` 的默认值。

### 2、顶层限制

`app-name` 单独处理，会改变运行时应用名称和 `get_uri_prefix()` 生成的 URI 前缀。它不会自动替换安装包名称、系统图标、应用标识、快捷方式或代码签名。

其余顶层字符串进入 `HARD_SETTINGS`。上游核对版本使用以下字段。

| 键 | 可用值及作用 |
| --- | --- |
| `conn-type` | `incoming` 仅接收连接。`outgoing` 仅发起连接。省略时不限制为其中一类。 |
| `disable-tcp-listen` | 严格为 `Y` 时禁用相应 TCP 监听路径，不等同于禁用全部网络传输。 |
| `disable-settings` | 严格为 `Y` 时禁用设置入口。 |
| `disable-ab` | 严格为 `Y` 时禁用地址簿。 |
| `disable-account` | 严格为 `Y` 时禁用账号功能。 |
| `disable-installation` | 严格为 `Y` 时禁用客户端的安装路径。 |

这五个开关用 `N` 或省略表示不启用。源码还读取 `password` 和 `salt`，但它们只适用于预置永久密码的专用存储格式，本功能不提供其生成或通用编辑。`logo` 和 `appicon` 在这里不会生效，图片资源请按第五章处理。

## 四、在自有客户端源码中配置验签

1. 完成第二章的密钥生成与备份，复制页面显示的完整验签公钥。
2. 在自有客户端源码仓库中初始化子模块，运行 `git submodule update --init --recursive`。
3. 在 `src/common.rs` 找到 `read_custom_client` 内的 `const KEY`，只把该常量替换为刚复制的 32 字节公钥对应的 Base64 文本。不要替换其他服务器公钥，不要把私钥写进源码。
4. 在管理台配置应用名称、默认值、覆盖值及客户端限制。需要保留草稿时点击「保存预置配置」。点击「下载签名 custom.txt」按当前页面配置生成文件。下载不会保存草稿，下载后不要再编辑文件内容。
5. 参照所选客户端版本的 Flutter 构建说明准备 Rust、Flutter 和原生依赖。上游核对版本可参考 `.github/workflows/flutter-build.yml`，请勿套用旧版 Sciter 的构建步骤。
6. 准备第五章的品牌资源后，按目标平台完成 Flutter 构建和打包。上游核对版本的桌面脚本入口为 `python3 ./build.py --flutter --hwcodec`。
7. 按第六章把下载的 `custom.txt` 放入实际发布包的加载位置，再检查安装包是否保留它。停止并重新启动客户端及相关后台进程，检查应用名称、配置和验签结果后再分发。后续配置仍用同一私钥签名时，不必仅因配置内容变化而替换源码公钥，但需要替换部署的 `custom.txt` 并重启。

Windows Authenticode、macOS 代码签名与公证以及移动平台签名需由自己的发布流程完成。

## 五、界面标志与应用图标

该版本的 Flutter `loadLogo()` 读取打包资源，不读取 `HARD_SETTINGS["logo"]`、Base64 图片或管理台图片地址。签名 `custom.txt` 不能单独改变首页标志。

在自己的客户端源码中放置导出的 PNG 图片，再重新构建 Flutter 资源。

```text
flutter/assets/logo.png
flutter/assets/logo_light.png
flutter/assets/logo_dark.png
flutter/assets/icon.png
```

亮色主题优先 `logo_light.png`，暗色主题优先 `logo_dark.png`，缺失时回退到 `logo.png`。标志在最大 300 × 60 个逻辑像素的区域内等比显示。原图可用分辨率更高的透明 PNG。`icon.png` 是界面图标，缺失或解码失败时回退到现有的 `assets/icon.svg`。

系统应用图标需要在各平台的构建资源中单独修改。

- Windows 可执行文件使用 `Runner.rc` 引入的 `flutter/windows/runner/resources/app_icon.ico`。
- macOS 应用使用 Xcode 资源与 `Info.plist` 引用的 `flutter/macos/Runner/AppIcon.icns`。
- Linux 需要检查 `build.py` 中打包的 `res/128x128@2x.png`、`res/scalable.svg` 及 `.desktop` 文件。
- Android 和 iOS 各自需要原生应用资源、构建与签名流程。

托盘还可能使用 Flutter 资源包中的 `icon.png`，缺失时使用编译进 Rust 的平台资源。请在构建后分别检查界面、系统、托盘和安装包图标。

## 六、确认 custom.txt 的加载位置

| 目标 | 上游核对版本的加载规则 |
| --- | --- |
| 桌面调试版 | 先读进程工作目录中的 `./custom.txt`。文件可读取时即处理并返回，即使签名错误也不会再尝试旁边的文件。不存在或不可读时再尝试可执行文件旁的路径。 |
| Windows/Linux 发布版 | 读取实际运行的可执行文件所在目录中的 `custom.txt`。便携版应核对解包后真正启动的程序目录。 |
| macOS 发布版 | 可执行文件目录再进入 `../Resources/custom.txt`，常见应用包路径为 `YourApp.app/Contents/Resources/custom.txt`。 |
| Android/iOS | 尚未验证外置配置文件的加载路径。该版本的 Dart 初始化传入空的 `customClientConfig`。存在 Rust/JNI 字符串入口不代表已完成移动端资源注入。 |
| Flutter Web | 不运行这套 Rust 读取器，无法按桌面文件路径加载 `custom.txt`。 |

更换配置后，退出并重新启动客户端及相关后台进程。请用实际安装包和升级包分别检查 `custom.txt` 是否保留。

## 七、分发与验收

### 1、区分下载门户与预配置包

「下载」中的「客户端下载门户」用于公布已经构建好的安装包。填写可信发行站点的公开 HTTPS 地址、平台、架构和 SHA-256。接收者从发行站点下载文件，门户不代为构建或签署安装包。

**自有签名与下载门户同时开启时，任何持有有效链接的人都能访问门户。** 关闭任一开关会隐藏门户并保留链接和安装包记录。若需永久停用某个链接，请撤销该链接。切勿用此门户分发密钥备份或含私有部署信息的包。

### 2、发布前检查

- 在独立测试环境确认公钥匹配、`custom.txt` 签名可验证，且未把私钥带入发布包。
- 分别检查已有用户配置和新配置目录下的默认值、覆盖值、地址簿预置及 WebRTC 本地选项，避免把旧值覆盖默认值误判为签名失败。
- 检查亮色与暗色标志、系统图标、安装后加载路径、重启后配置和更新后的资源保留情况。
- 关闭自有签名功能后，确认专属菜单隐藏，新的签名和密钥生成请求被后端拒绝。
- 上游核对版本的 `src/hbbs_http/record_upload.rs` 中 `ENABLE` 的默认值为 `false`，`src/server/video_service.rs` 仅在开启时创建上传线程。录屏策略和上传接口需要单独验收，不能以签名成功推断自动上传可用。

自有签名只证明配置来自你信任的私钥持有者，不提供官方 RustDesk 签名、官方商业许可、完整 Pro 功能、服务端连接 ACL 或即时撤销保证。也不能阻止能够修改源码或替换二进制的用户移除限制。分发自己的构建时，仍需遵守客户端及其依赖的许可证和商标要求。
