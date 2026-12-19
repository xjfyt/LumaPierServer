# TailRemote 借鉴记录

> **状态** — CURRENT · 连接质量和资源统计<br>
> **对应代码** — `resources/web/js/src/guest-viewer.ts`、`crates/server/build.rs`、客户端 `tools/lumapier-windows/measure-package.ps1`<br>
> **维护提示** — 修改统计起止点、编解码选型或分发范围时复核。<br>
> **最后验证** — 2026-12-20

## 一、观察与取舍

核对 [fcf3144 的浏览器面板](https://github.com/LewisOrton/tailremote/blob/fcf31442351744d04ca732b5cd0fa0e9da79eb20/web/panels.js)和[发布脚本](https://github.com/LewisOrton/tailremote/blob/fcf31442351744d04ca732b5cd0fa0e9da79eb20/windows/release.ps1)。其原生被控端与浏览器主控分工不同于 LumaPier 的完整桌面包。其 Windows 约 0.52 MB 指压缩后的被控端分发包，浏览器承担主控，另有网络和系统编解码依赖。LumaPier 完整包同时包含主控、被控、界面和兼容运行时。比较包体时应分别列出下载大小、展开大小和所需外部运行时。

## 二、落地记录

2026-12-19 新版网页会话在首次成功绘制后显示等待和收帧后耗时，资源按请求协商 gzip。Windows 接入包单独汇总压缩与展开占用。编码器竞速与文件传输让速仍待实验，不能用安装包大小推断交互帧率。

## 三、远程画面和输入

参考其 [采集帧处理](https://github.com/LewisOrton/tailremote/blob/fcf31442351744d04ca732b5cd0fa0e9da79eb20/windows/host/media/EncoderFrame.cpp)与[编码器选型](https://github.com/LewisOrton/tailremote/blob/fcf31442351744d04ca732b5cd0fa0e9da79eb20/windows/host/media/EncoderSelection.cpp)，保留现有信令、授权和中继协议，独立实现等待、解码和输入调度。

| 场景 | 已落地的处理 | 复验观察 |
| --- | --- | --- |
| 原生被控 | 当前帧按实际订阅者等待，屏幕和相机独立。超时前持续检查隐私状态 | 并发隔离测试覆盖同编号双源和 4 万次回执。旧版网页回执不含帧号，无法精确识别跨帧迟到的同连接回执 |
| 原生主控 | 统一关键帧和差分帧队列，刷新后隔离旧通知。断链等待关键帧并限制刷新频率 | 模拟溢出窗口内 1,000 帧只要求一次刷新。静止副屏不再阻塞其他屏幕调速 |
| 浏览器主控 | 优先使用 WebCodecs VP9，按需加载 OGV 与 YUVCanvas，保留关键帧回退。分屏失效后丢弃迟到结果 | 原生路径首载少请求两份脚本，合计 170,139 字节，未压缩。另有按需加载的 WASM 依赖 |
| 浏览器指针 | 只合并无按键、无修饰键的绝对鼠标移动，约 4 毫秒一次。拖动、触控、笔和指针锁保留顺序 | 一秒 1,000 次模拟移动，布局读取和发送调用各 1,000 → 251，末位置一致 |

当浏览器需要 WASM 时，服务器只对清单内的脚本和模块提供预压缩资源。一次本地构建中，SIMD 版解码器、配套脚本和共享 Worker 三项合计由 280,838 字节降为 99,164 字节，普通版三项由 262,123 字节降为 96,888 字节。两组按实际支持选择其中一组，不重复计入原生解码路径。统计不含 HTTP 头、页面或图片。

[复验脚本与环境](../../../resources/web/VENDOR.md)使用本机 Chromium 和 1280×720 合成 VP9。一次对照中，普通和访客各绘制并确认 61 帧。去掉首帧后，普通会话收帧至绘制的中位数从 WASM 的 8.2 ms 降到 3.9 ms，访客从 8.5 ms 降到 3.4 ms。计时受主机负载和浏览器影响，不含采集、真实网络与显示扫描。未与 TailRemote 进行同机端到端对跑，不据此承诺跨网帧率或耗电量。

[返回借鉴总览](../00-overview.md)
