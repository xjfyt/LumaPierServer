# CrossDesk 借鉴记录

> **状态** — DRAFT · 仅调研，未移植<br>
> **维护提示** — 选用、升级或放弃此来源时复核基线并记录改造差异。<br>
> **最后验证** — 2026-12-12（静态核对）

## 一、来源与观察

[本地 dev 58378cca](https://github.com/kunkundi/crossdesk/tree/58378cca5629abb7dc884df5827bc9ddecab321c)，比 v1.7.10 多 3 个提交。

[桌面墙](https://github.com/kunkundi/crossdesk/blob/58378cca5629abb7dc884df5827bc9ddecab321c/docs/deskhub.md)提供只读放大、显式接管、离屏管理、分组和带宽预算设计。[用户指南](https://github.com/kunkundi/crossdesk/blob/58378cca5629abb7dc884df5827bc9ddecab321c/docs/USER_GUIDE.md)用于比较配对、邀请、文件和诊断。

## 二、落点和差异

拟用于桌面设备视图、可选预览与协作。

仅借鉴操作体验，保留 RustDesk Flutter、现有音视频与传输层。先测临时偏好和多窗口互扰。桌面墙订阅不能拖低普通会话体验。

## 三、变更记录

2026-12-12 首次登记。已独立实现[设备状态墙和趋势](../../04-modules/01-console.md)。未移植媒体协议或多画面直播，另见 X01 至 X05。

[返回借鉴总览](../00-overview.md)
