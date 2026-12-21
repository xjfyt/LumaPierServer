# LumaPier Web Client v1 离线启动资源

网页远控入口为 `/webclient/`，由 `web/src/connect/` 构建。普通会话与访客会话复用这里的画布和通信组件，分别使用本站客户端账号和访客授权。经典版 `/webclient/index.html` 从本站加载随包提供的 CanvasKit、Roboto 和简体中文字体，中文字体按需加载。离线启动指访问本站时无需访问公网 CDN。实际使用仍需能访问配置的服务端。

## 一、来源与许可

- [CanvasKit 0.37.1](https://registry.npmjs.org/canvaskit-wasm/-/canvaskit-wasm-0.37.1.tgz) 取自 npm 发布包的 `package/bin/` 默认构建，版权归 Google Inc. 及贡献者，见 [BSD-3-Clause 许可](vendor/canvaskit-0.37.1/LICENSE)。发布包 SHA-256 为 `4ea82f2c8e4f03538d95ae3f4e2e83fed04cb9a7508f72b5dd7e61c0de30bf14`。
- [Roboto Regular 2.137](https://fonts.gstatic.com/s/roboto/v20/KFOmCnqEu92Fr1Me5WZLCzYlKw.ttf) 来自 Google Fonts 的 v20 文件。Copyright 2011 Google Inc. All Rights Reserved. 适用 [Apache License 2.0](assets/fonts/Roboto-LICENSE.txt)，[许可来源](https://github.com/googlefonts/roboto-2/blob/main/LICENSE)。
- [Noto Sans SC Regular 2.002](https://fonts.gstatic.com/s/notosanssc/v26/k3kXo84MPvpLmixcA63oeALhL4iJ-Q7m8w.otf) 来自 Google Fonts 的 v26 文件。© 2014–2020 Adobe. 适用 [SIL Open Font License 1.1](assets/fonts/NotoSansSC-LICENSE.txt)，[许可来源](https://github.com/notofonts/noto-cjk/blob/main/Sans/LICENSE)。

## 二、SHA-256 清单

| 文件 | SHA-256 |
| --- | --- |
| `vendor/canvaskit-0.37.1/canvaskit.js` | `c4de5e9fe0f6bff1f36eed04e68c6f65c12cc5af9b4b5e9cb4cd2d48dbcb6a66` |
| `vendor/canvaskit-0.37.1/canvaskit.wasm` | `4bde01af0b438db774fcc060b07c0787bc67167831fcbc8c3c9157616dc6b330` |
| `vendor/canvaskit-0.37.1/LICENSE` | `d27678cba0d529e77201e2d2a053628143e986aad8f1e77f7039ad4366c8f978` |
| `assets/fonts/Roboto-Regular.ttf` | `017c0be9aaa6d0359737e1fa762ad304c0e0107927faff5a6c1f415c7f5244ed` |
| `assets/fonts/Roboto-LICENSE.txt` | `c71d239df91726fc519c6eb72d318ec65820627232b2f796219e87dcf35d0ab4` |
| `assets/fonts/NotoSansSC-Regular.otf` | `a2b93e6c2db05d6bbbf6f27d413ec73269735b7b679019c8a5aa9670ff0ffbf2` |
| `assets/fonts/NotoSansSC-LICENSE.txt` | `6a73f9541c2de74158c0e7cf6b0a58ef774f5a780bf191f2d7ec9cc53efe2bf2` |

本仓库构建的会话脚本按 Git 的 LF 文件内容校验。缓存标识为 `lumapier-0.1.0-10`，独立于发行标签。

| 文件 | SHA-256 |
| --- | --- |
| `js/dist/index.js` | `4370430dabef2e96e872e8467200a222d25d777786325f47965454ffe19ac649` |
| `js/dist/vendor.js` | `bf769604079186d86e2f8f854da1642ae53fc7cdc7c9af91fdafab52ec8f42e5` |

## 三、更新与验证

1. 刷新上游 Flutter 编译产物时，保留 `main.dart.js` 对本地 CanvasKit 和字体的引用。当前编译包仅启用本地简中字体回退，其他文字中未被本地字体覆盖的字符可能显示为方框。
2. 保留入口中移除 Firebase 初始化、页面统计及公共服务器延迟探测的改动。服务地址优先使用显式配置，未配置时默认使用本站主机。
3. 将 `js/` 复制到仓库外的空目录，用 Node.js 24 依次执行 `npm ci --ignore-scripts`、`node --test connection.test.cjs` 和 `npm run build`。对比并同步 `dist/` 里的运行脚本及上表校验值，在 `index.html` 和 `guest.html` 中同步递增缓存版本，最后在 `flutter_service_worker.js` 中按 Git 的 LF 文件内容更新已有条目的 MD5。请勿把依赖目录嵌入服务端。
4. 在空白浏览器环境中仅允许本站 HTTP 流量，打开 `/webclient/`，核对首帧能看到远程 ID 输入框。检查控制台无加载异常，且打开空白入口时没有外部请求或 WebSocket 连接。
5. 保留上一版经典入口的 Service Worker 和旧脚本缓存，再加载新版普通会话与访客入口。两者都应请求带新版本号的 `js/dist/index.js`。访问 `/webclient/index.html` 后检查新 Service Worker 已激活，旧脚本不再命中。

## 四、网页会话与本机复验

控制台单击设备后，网页远控 v1 只接收目标 ID、设备记录号、账号编号和点击时间。提示保存在目标标签页，读取即清除，30 秒后失效。网页客户端用自己的登录会话向本站核对账号和设备归属，仅当同一账号名下的在线设备和记录号都匹配时自动打开查看器。控制台会话不用于网页客户端登录，设备端的密码或确认要求继续生效。

复验时分别用已登录的同一账号、另一账号和未登录的网页客户端打开目标。第一种情况进入查看器，第二种情况提示切换账号并清空目标，第三种情况要求登录并手动确认。普通链接只预填 ID。刷新查看器不会自动重连，访客链接仍使用单独的授权流程。

通过 `/webclient/#/?id=设备编号&mode=watch` 选择观看模式，仍需网页账号登录及设备授权。观看模式单独使用一次性 `lumapier.connect.watch`，要求 `viewOnly: true` 与 `viewer.html#watch` 同时匹配。缺少标记、交接冲突、账号不符或超时均停止，旧版查看器无法读取观看交接。观看时可全屏和切换显示器，网页不发送键鼠、触摸或输入法内容，也不与设备同步剪贴板。对端恢复键盘权限不改变此模式。该选项只约束本次查看器的行为，管理员仍需在设备端独立配置访问权限。

在工具栏打开「画面」可选适应窗口或原始大小。原始大小按画面像素对应 CSS 像素，较大画面可用滚动条查看。需要拖动时，开启「本地平移」，再次点击恢复控制。观看模式和设备撤销输入权限时可直接平移。画面面板内可刷新图像，按会话请求流畅、均衡、高清画质和 10、15、30、60 FPS 上限。实际帧率由设备、画面变化和网络状况决定。面板每秒统计浏览器绘制帧数及收到的 VP9 数据量，接收速率不含音频、协议头及网络开销，首帧耗时单独显示。

设备增减显示器时，网页保留仍有效的显示器选择。当前画面移除后暂停输入，待设备返回切屏确认及新画面，或新画面确认回到首个显示器后再恢复。全部显示器暂时消失时，页面等待设备重新报告可用显示器。此行为依赖设备保持连接并继续发送显示器变更。

网页协议字段与客户端 `libs/base/protos/message.proto` 对齐。重新生成 `js/src/message.ts` 时核对 `OptionMessage.custom_fps` 第 11 项、`Message.peer_info` 第 25 项和 `VideoFrame.display` 第 14 项。独立的显示器变更消息不触发登录流程，也不使用其中固定为零的当前屏幕编号。

普通会话 `/webclient/viewer.html` 和访客会话 `/webguest/` 优先用 WebCodecs 解码 VP9，直接绘制并释放输出帧。浏览器缺少该能力、原生解码出错或一批数据 2 秒内没有输出时，会按需从本站加载 OGV、YUV Canvas 和 VP9 WASM。经典版继续使用 OGV。切屏或断开时关闭旧解码器，迟到的输出不会覆盖新画面。

网页按批次确认视频，批内依次解码并绘制最后一帧。启动阶段保留首批，正常播放最多排队 4 批，包含正在解码的批次，每批最多 32 个包。遇到缺帧时请求关键帧，等新关键帧到达后再继续处理依赖它的差分帧。普通无按键、无修饰键的绝对鼠标悬停以 4 毫秒为目标间隔保留最新位置。两类入口的单测均模拟每秒 1,000 次移动，布局读取与发送各为 251 次。拖动、触控、笔和指针锁保持原有事件顺序。

网页按物理键追踪最初发出的字符。例如先松开 Shift 再松开 A 时，两次字母事件都携带大写 A。切屏、失焦或主动退出时，如果依然允许输入，网页会先释放已按下的鼠标按钮和实体键。收到撤权或远端断开通知时只清理本地状态，包括指针捕获、待发位置和未提交的输入法文字。恢复权限后，先前的抬起和重复按键不会被转发。软键盘在空输入框里退格时发送一对 Backspace 事件。

普通与访客会话的桌面工具栏提供「本机输入法」。默认按原方式向远端发送按键。打开后，点击远端文本框，网页下方的输入栏保持焦点。在 Windows 上可用 Win+空格选择本机输入法，按本机输入法的习惯切换中英文。拼音和选词按键留在本机，确认的文字只发送一次。选词结束后，回车、退格、方向键和 Ctrl+A 等快捷键继续作用于远端。Ctrl+V 使用本机剪贴板，受剪贴板权限限制。再次点击该按钮恢复原键盘模式。触屏设备直接显示文字输入栏，点击后调起软键盘。仅查看时隐藏输入控件。

复验时可分别打开普通和访客会话，使用微软拼音在远端记事本中输入「中文」。检查候选词翻页时远端光标不移动，取消选词或切到工具栏时不会发出拼音草稿。确认选词后继续输入英文并退格，再关闭「本机输入法」，检查 Shift 能再次传到远端。

需要对比两条播放路径时，在 `tools/console-smoke/` 执行 `npm ci --ignore-scripts`，将 `CHROME_BIN` 指向支持 VP9 编解码的 Chromium 可执行文件。回到服务端仓库根目录执行以下命令，其中 `WEB_BUILD` 是第三节中已安装依赖、包含 `src/` 和 `package.json` 的临时目录。

```sh
node tools/console-smoke/viewer-vp9.mjs "$WEB_BUILD"
```

脚本用内存构建替换会话启动过程，拦截 HTTP 和 WebSocket，在隔离浏览器中生成 1280×720 视频。普通和访客入口各验证原生解码、强制 WASM、首批失败、播放中失败和无输出超时。检查首尾像素、画布尺寸、绘制数、回执数和回退资源请求。正常路径各播放 61 帧，单列首帧耗时，后 60 帧记录从收到数据到绘制的中位数及 P95。`taskMs` 为 Chromium 主线程任务累计时间。计时仅供本机对比，不含实际网络延迟，无法反映整机 CPU 占用。

两条正常播放路径分别覆盖桌面和 390×844 触摸视口。视频绘制完成后，脚本在内存里编解码 Protobuf 输入消息，核对按键配对、撤权、拖动中切屏，以及窄屏下的触摸、输入法中断和退格行为。两种入口共 8 组播放与输入联测，另有 6 组回退测试和 2 组观看模式测试。观看模式核对桌面和触屏下的权限变化、切屏和输入限制。以上 10 组正常播放和观看测试还核对画质与帧率消息、实时统计、原始比例、平移、负坐标副屏、显示器移除与恢复，桌面进入全屏，触摸设备切换横竖屏。测试不连接真实设备。
