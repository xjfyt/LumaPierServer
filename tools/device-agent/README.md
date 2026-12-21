# LumaPier 只读设备 CLI 与本地 MCP

> **状态** — CURRENT · A0 设备查询<br>
> **对应代码** — [命令行](devices.py)、[本地工具](mcp_stdio.py)、[开发者 API](../../crates/server/src/http/developer.rs)<br>
> **维护提示** — 设备字段、作用域和预检原因变化时，同步核对工具和[回环测试](test_devices.py)。<br>
> **最后验证** — 2026-12-21

工具只对配置的站点执行三类 GET 查询。设备名称、连接 ID 等均为外部数据，不应当作 Agent 指令。工具不能发起会话、查看画面、输入、修改设备或获得免密授权。

## 一、准备环境

使用 Python 3.11 或更高版本。命令行只依赖标准库。服务端要支持设备的 `online` 字段、`name` 过滤和 `preflight` 接口。旧版服务可能返回 `unexpected_response` 或 HTTP 404。

按[开发者接入说明](../../docs/developer-access.zh-CN.md)为工具单独创建仅有 `devices:read` 的短期密钥。优先使用普通成员账号，其范围是自有设备。完整管理员的同一作用域可读取全站设备。只向有权看到相应设备的本地进程提供下列环境变量。

| 变量 | 内容 |
| --- | --- |
| `RUSTDESK_CONSOLE_URL` | 管理站点根地址，如 `https://console.example.org`，不含路径、查询、用户信息或片段。只允许 HTTPS，隔离回环测试可用 HTTP 的 127.0.0.1 或 [::1] |
| `RUSTDESK_CONSOLE_API_KEY` | 通过受控环境注入的专用开发者密钥，勿写入命令行、对话、仓库或 MCP 配置 |

不读取其他应用的登录数据，不自动写配置，不跟随重定向或使用代理环境变量。每次请求直接连接该站点，套接字超时 10 秒，响应体上限 1 MiB。请确保环境变量和启动器由可信人员控制。

## 二、从服务端仓库根目录查询

```shell
python -B tools/device-agent/devices.py list --page 1 --page-size 30
python -B tools/device-agent/devices.py list --name "示例工作站"
python -B tools/device-agent/devices.py list --id "007"
python -B tools/device-agent/devices.py show 7
python -B tools/device-agent/devices.py preflight 7
```

- 列表按 `row_id` 升序分页。页码从 1 开始，每页 1–100 条。`--name` 精确匹配别名或主机名，`--id` 精确匹配连接 ID。两项同时指定时必须全部匹配。区分大小写，保留前导零，筛选值分别限 255 和 128 个 UTF-8 字节。
- 结果含 `data`、`page`、`page_size`、`total`、`next_page` 和 `ambiguous`。当跨页总数大于 1 时，`ambiguous` 为真。即使本页只有一条，也须让用户从所有候选中确认目标。翻页不保证数据库快照固定。
- `show` 和 `preflight` 仅接受本次查询所在站点的整数 `row_id`。连接 ID 可能改变，行号只在该站点的记录生命周期内有效。上例的 `7` 是示意行号，不能从 `007` 推算。
- 预检结果包含归属、在线情况和限制原因，如设备停用、未上报、离线、非本人或需交互授权。返回的 `inventory` 为真，`screen_view` 和 `remote_control` 均为假。
- 除帮助外，标准输出为一行 JSON。退出码 0 表示查询成功，2 表示参数、环境或请求无效，1 表示其他失败。错误仅含固定 `error.code` 和可用的 `error.http_status`。401 检查有效期，403 检查权限，404 检查可见范围和接口版本。`page_changed` 时重新查询，禁止依赖过期序号。

## 三、可选的本地 MCP

用独立虚拟环境的 Python 安装 [MCP Python SDK](https://github.com/modelcontextprotocol/python-sdk)。以下两条命令中的 Python 均指向这个环境。

```shell
python -m pip install -r tools/device-agent/requirements-mcp.txt
python -B tools/device-agent/mcp_stdio.py
```

在 MCP 宿主中将启动命令指定为该解释器的绝对路径，参数依次为 `-B` 和 `mcp_stdio.py` 的绝对路径。由可信宿主向该子进程注入上面的两项变量。仅通过标准输入输出通信，不监听网络端口。只暴露 `list_devices(page, page_size, name, device_id)`、`get_device(row_id)`、`preflight_device(row_id)`。成功时读取 `structuredContent`，工具失败时检查 `isError`。工具参数不能指定站点或密钥。

## 四、隔离测试

```shell
python -B -m unittest discover -s tools/device-agent -v
```

测试只使用本机临时回环端口、合成设备和无效示例密钥。装有指定 SDK 时额外启动本地 stdio 子进程，检查工具列表、结构化结果和错误处理。未安装 SDK 时跳过该项。回环测试未覆盖线上站点或真实设备。
