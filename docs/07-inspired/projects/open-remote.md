# OpenRemote 的观看权限、会话统计与设备界面

> **状态** — CURRENT · 移动观看与桌面通道统计的源码对照<br>
> **对应代码** — [设备角色](../../../crates/server/src/services/desktop_devices.rs) · [实时会话](../../../crates/server/src/http/desktop_live/hub.rs) · [桌面通道统计](../../../crates/server/src/http/desktop_live/hub/overview.rs)<br>
> **维护提示** — 更换参考版本、调整观看方权限、统计来源或网页连接入口时复核。<br>
> **最后验证** — 2026-12-29（本地源码，未运行 OpenRemote）

## 一、参考版本和范围

核对 [OpenRemote 0.5.0+125](https://github.com/pepedd864/open-remote/blob/cde297effcdcad1f51556e9c8cffcb93df3fd3d2/apps/openremote/pubspec.yaml)（提交 `cde297effcdcad1f51556e9c8cffcb93df3fd3d2`）。[NOTICE](https://github.com/pepedd864/open-remote/blob/cde297effcdcad1f51556e9c8cffcb93df3fd3d2/NOTICE) 标明原创部分采用 GPL-3.0-only 并附署名条款，第三方材料另有许可。本次参考权限区分、统计口径和界面表达，在本站 Rust 服务与 React 前端独立实现，未引入对方源码、素材或 WebRTC 服务。

## 二、改造记录

| OpenRemote 参考 | 2026-12-29 服务端改动与差异 |
| --- | --- |
| [账号设备状态](https://github.com/pepedd864/open-remote/blob/cde297effcdcad1f51556e9c8cffcb93df3fd3d2/internal/signal/accounts.go#L500)、[请求与批准模式](https://github.com/pepedd864/open-remote/blob/cde297effcdcad1f51556e9c8cffcb93df3fd3d2/internal/signal/server.go#L736) | OpenRemote 分开判断在线、可接听和忙碌状态，并核对获准模式。本站以 `lumapier-viewer:` 和 Android 或 iOS 平台识别移动观看方。目录只列本人 Windows 电脑，邀请还须满足在线、v2、同账号和 `watch=true`。手机不能作为被呼叫目标。 |
| [活动会话登记](https://github.com/pepedd864/open-remote/blob/cde297effcdcad1f51556e9c8cffcb93df3fd3d2/internal/signal/admin.go#L140)、[路径信息来源](https://github.com/pepedd864/open-remote/blob/cde297effcdcad1f51556e9c8cffcb93df3fd3d2/internal/signal/path.go#L105) | 本站在[管理员总览](../../../web/src/components/DesktopOverview.tsx)单列当前 API 进程的在线终端、已接通会话、其中仅观看的会话和共用名额。邀请待确认和工具任务也占名额。计数与 hbbs 设备分开，不推断传输路径、首帧时间或集群容量。 |
| [界面色板](https://github.com/pepedd864/open-remote/blob/cde297effcdcad1f51556e9c8cffcb93df3fd3d2/packages/openremote_ui/lib/src/foundation/tokens.dart)、[设备卡片](https://github.com/pepedd864/open-remote/blob/cde297effcdcad1f51556e9c8cffcb93df3fd3d2/packages/openremote_ui/lib/src/components/device.dart) | [管理台](../../../web/src/styles.css)按明暗主题定义侧栏、卡片和分隔色。[网页连接卡片](../../../web/src/connect/DeviceTile.tsx)显示平台、编号和已知在线状态，最近记录不推断在线。网页沿用原有连接路径。 |

电脑按本机策略接受后，手机经 WSS 接收整帧 JPEG。该身份不开放控制、文件、电源、应用启动或直连。目录、邀请、撤销和旧版兼容条件见[接口契约](../../10-developer-api/01-contract.md)。[管理台说明](../../04-modules/01-console.md)列出读取失败与旧站点缺少统计字段时的显示差异。

## 三、验证边界

[移动观看测试](../../../crates/server/src/http/desktop_live/mobile_tests.rs)和[计数测试](../../../crates/server/src/http/desktop_live/overview_tests.rs)核对服务端行为。[联调脚本](../../../tools/smoke_desktop.py)使用模拟客户端，手机真机解码、后台清屏和 Windows 实际采集仍需端侧验证。

[返回借鉴总览](../00-overview.md)
