# KuKu Remote 借鉴记录

> **状态** — CURRENT · 设备关注和连接诊断<br>
> **对应代码** — `web/src/components/DeviceWatch.tsx`、`web/src/resource/ResourcePage.tsx`、客户端 `src/client.rs`<br>
> **维护提示** — 新增设备范围、屏幕预览或链路切换时复核。<br>
> **最后验证** — 2026-12-19

## 一、观察与取舍

核对 [4a2235c 的屏幕墙](https://github.com/kukuvm/kuku-remote/blob/4a2235c7bf7da6474f70aadbadd67217b1da3714/src/components/ScreenWallGridView.tsx)与[开源边界](https://github.com/kukuvm/kuku-remote/blob/4a2235c7bf7da6474f70aadbadd67217b1da3714/README.zh-CN.md#L300)。官方云控制面不在该开源仓内。借鉴固定设备、首帧确认和链路分类，未复制云服务或接入第三方账户。

## 二、落地记录

2026-12-19 按浏览器和账号保存设备行号，关注视图复用原设备列表权限与筛选。普通网页和访客会话在当前屏幕真正绘制后才开放获准的输入。自编原生端有限频连接路径日志。没有后台抓图、自动连接或热切换。

[返回借鉴总览](../00-overview.md)
