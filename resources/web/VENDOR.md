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

## 三、更新与验证

1. 刷新上游 Flutter 编译产物时，保留 `main.dart.js` 对本地 CanvasKit 和字体的引用。当前编译包仅启用本地简中字体回退，其他文字中未被本地字体覆盖的字符可能显示为方框。
2. 保留入口中移除 Firebase 初始化、页面统计及公共服务器延迟探测的改动。服务地址优先使用显式配置，未配置时默认使用本站主机。
3. 将 `js/` 复制到仓库外的空目录，用 Node.js 24 依次执行 `npm ci --ignore-scripts`、`node --test connection.test.cjs` 和 `npm run build`。对比并同步 `dist/` 里的运行脚本，在 `flutter_service_worker.js` 中按 Git 的 LF 文件内容更新已有条目的 MD5，在 `index.html` 中递增缓存版本。请勿把依赖目录嵌入服务端。
4. 在空白浏览器环境中仅允许本站 HTTP 流量，打开 `/webclient/`，核对首帧能看到远程 ID 输入框。检查控制台无加载异常，且打开空白入口时没有外部请求或 WebSocket 连接。
