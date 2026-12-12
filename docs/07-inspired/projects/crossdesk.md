# CrossDesk 借鉴记录

> **状态** — CURRENT · 已采用状态墙和诊断交互，保留后续研究项<br>
> **对应代码** — `web/src/pages/OverviewPage.tsx`、`web/src/pages/DiagnosticsPage.tsx`、`web/src/components/ActivityTrend.tsx` 和客户端 Windows 工具<br>
> **维护提示** — 选用、升级或放弃此来源时复核基线并记录改造差异。<br>
> **最后验证** — 2026-12-13

## 一、来源与观察

[本地 dev 58378cca](https://github.com/kunkundi/crossdesk/tree/58378cca5629abb7dc884df5827bc9ddecab321c)，比 v1.7.10 多 3 个提交。

[桌面墙](https://github.com/kunkundi/crossdesk/blob/58378cca5629abb7dc884df5827bc9ddecab321c/docs/deskhub.md)提供只读放大、显式接管、离屏管理、分组和带宽预算设计。[用户指南](https://github.com/kunkundi/crossdesk/blob/58378cca5629abb7dc884df5827bc9ddecab321c/docs/USER_GUIDE.md)用于比较配对、邀请、文件和诊断。

## 二、落点和差异

| 参考体验 | LumaPier 的实施范围 |
| --- | --- |
| 集中查看多台设备 | 当前页设备卡、在线状态、所属分组及筛选。完整管理员和普通成员可见范围不同。未订阅实时桌面 |
| 运行与质量判断 | 活跃设备、连接与七日趋势采用管理端心跳和审计统计。Windows 检测只度量 HTTP 请求耗时，无法推断会话帧率 |
| 就地诊断和交接 | 启动器提供本地文本报告，后台诊断可下载白名单 JSON。两端均由用户主动操作，保留 RustDesk 原有确认流程 |

保留 RustDesk Flutter、现有音视频和传输层。多画面预览、显式接管、音视频性能和带宽预算仍需端侧方案，见[验收矩阵](../../08-progress/01-acceptance.md)。

## 三、变更记录

2026-12-12 首次登记。已独立实现[设备状态墙和趋势](../../04-modules/01-console.md)。未移植媒体协议或多画面直播，另见 X01 至 X05。

2026-12-13 加入成员可连接设备范围、审计时区、Windows 诊断和服务器容量交接，补充[运维手册](../../05-maintenance/02-operations.md)。

[返回借鉴总览](../00-overview.md)
