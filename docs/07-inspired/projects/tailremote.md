# TailRemote 借鉴记录

> **状态** — CURRENT · 连接质量和资源统计<br>
> **对应代码** — `resources/web/js/src/guest-viewer.ts`、`crates/server/build.rs`、客户端 `tools/lumapier-windows/measure-package.ps1`<br>
> **维护提示** — 修改统计起止点、编解码选型或分发范围时复核。<br>
> **最后验证** — 2026-12-19

## 一、观察与取舍

核对 [fcf3144 的浏览器面板](https://github.com/LewisOrton/tailremote/blob/fcf31442351744d04ca732b5cd0fa0e9da79eb20/web/panels.js)和[发布脚本](https://github.com/LewisOrton/tailremote/blob/fcf31442351744d04ca732b5cd0fa0e9da79eb20/windows/release.ps1)。其原生被控端与浏览器主控分工不同于 LumaPier 的完整桌面包。只借鉴分段计时和分项统计，未迁移媒体引擎。

## 二、落地记录

2026-12-19 新版网页会话在首次成功绘制后显示等待和收帧后耗时，资源按请求协商 gzip。Windows 接入包单独汇总压缩与展开占用。编码器竞速与文件传输让速仍待实验，不能用安装包大小推断交互帧率。

[返回借鉴总览](../00-overview.md)
