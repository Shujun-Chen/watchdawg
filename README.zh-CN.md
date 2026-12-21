# Watchdawg 看门狗

**让 MacBook 合盖后保持唤醒，后台任务继续跑；内置看门狗，到时间、电量过低或 SoC 过热时自动恢复休眠。**

[English](README.md) | 中文

<p align="center">
  <a href="https://github.com/Shujun-Chen/watchdawg"><img src="https://img.shields.io/badge/Rust-1.80%2B-000000?style=flat-square&logo=rust" alt="Rust"></a>
  <a href="https://github.com/Shujun-Chen/watchdawg"><img src="https://img.shields.io/badge/Go-1.22%2B-00ADD8?style=flat-square&logo=go" alt="Go"></a>
  <a href="https://github.com/Shujun-Chen/watchdawg"><img src="https://img.shields.io/badge/TypeScript-5.x-3178C6?style=flat-square&logo=typescript" alt="TypeScript"></a>
  <a href="https://github.com/Shujun-Chen/watchdawg"><img src="https://img.shields.io/badge/platform-macOS%2026%2B%20(Apple%20Silicon)-blue?style=flat-square&logo=apple" alt="macOS 26+ Apple Silicon"></a>
  <a href="https://github.com/Shujun-Chen/watchdawg/blob/main/LICENSE"><img src="https://img.shields.io/badge/license-MIT-green?style=flat-square" alt="MIT License"></a>
  <a href="https://github.com/Shujun-Chen/watchdawg/commits/main"><img src="https://img.shields.io/github/last-commit/Shujun-Chen/watchdawg?style=flat-square" alt="最后提交"></a>
</p>

> 仓库名：**watchdawg**（中文名「看门狗」对应到这里）。命令行程序名是 `watchdawg`。

## 目录

- [为什么需要 Watchdawg](#为什么需要-watchdawg)
- [技术架构](#技术架构)
- [特性](#特性)
- [安装](#安装)
- [快速开始](#快速开始)
- [用法](#用法)
- [配置](#配置)
- [工作原理](#工作原理)
- [过热保护](#过热保护)
- [状态面板](#状态面板)
- [安全底线](#安全底线)
- [构建与测试](#构建与测试)
- [FAQ](#faq)
- [贡献](#贡献)
- [许可](#许可)
- [致谢](#致谢)

## 为什么需要 Watchdawg

macOS 默认合盖就强制休眠，`caffeinate` 挡不住。真正的开关是 `pmset -a disablesleep 1`，但它有两个坑：需要 `sudo`，而且跨重启保留——忘了关、把机器塞进包里就会过热。

Watchdawg 把这个开关包成一个有期限的会话，配一个以 root 运行的看门狗进程。会话结束（超时、电池供电且电量过低、SoC 温度过高）时自动执行 `disablesleep 0` 并清理状态，且不需要你再输一次密码。

## 技术架构

| 部分 | 语言 | 职责 |
|---|---|---|
| `rust/` | Rust | 核心：命令行（`on` / `off` / `status` / `help`）、root 看门狗循环、pmset / 电池 / SMC 读取、全部安全判定 |
| `server/` | Go | 可选只读状态面板 `watchdawg-web`：内嵌前端，提供 `/api/status` 与 `/api/log`，内部调用 `watchdawg status --json` |
| `server/web/` | TypeScript | 面板前端（`src/main.ts`，打包到 `dist/app.js`） |

命令行参数、环境变量、状态文件与日志文案都与此前的单文件版本保持一致。`pmset`、`ps`、`/usr/libexec/smcDiagnose` 都是系统命令行工具，由 Rust 二进制直接调用，不需要 cgo 或 Objective-C 桥接。

## 特性

- ⏱ **限时会话** — `on [分钟]`，默认 120 分钟；到点自动恢复休眠。
- 🔋 **低电量保护** — 电池供电时电量低于 20%（可调）自动恢复休眠。
- 🌡 **过热保护** — 读取系统 `/usr/libexec/smcDiagnose` 的 SoC 热点温度，连续 3 次（可调）≥ 95°C 立即恢复；电池温度 ≥ 45°C 作为辅助判据。
- 🔒 **不再重复要密码** — 看门狗以 root 运行，自动恢复休眠无需再输 sudo 密码。
- 🧹 **残留状态检测** — `status` 在 disablesleep 仍为 1 而看门狗未运行时给出警告（例如重启后残留）并提示如何恢复。
- 🚨 **诚实失败** — 读不到 SMC 温度时不会假装正常：每次检查记 `thermal: SMC unreadable`，`status` 显示过热保护不可用。
- 📊 **可选状态面板** — 本地网页查看剩余时间、电池、温度、阈值与最近日志。
- 📴 **不联网** — 命令行程序不打开任何网络连接；面板服务只监听回环地址。

## 安装

运行要求：

- Apple Silicon Mac（M 系列），macOS 26 或更高（过热保护在 macOS 27 实测）
- 编译核心需要 Rust 工具链（`cargo`）；可选面板需要 Go 1.22+ 与 Bun
- 每次 `on` 需要一次 `sudo` 授权（看门狗本身以 root 运行）
- 读取温度依赖系统自带的 `/usr/libexec/smcDiagnose`

```bash
git clone https://github.com/Shujun-Chen/watchdawg.git
cd watchdawg
make build            # Rust 核心 + 面板（只要核心可只跑 make build-rust）
./rust/target/release/watchdawg status
```

可选——放进 `PATH`：

```bash
make install          # 复制二进制到 ~/.local/bin/watchdawg
```

## 快速开始

```bash
./rust/target/release/watchdawg on 90      # 保持唤醒 90 分钟（需要输一次 sudo 密码）
# 合盖，让后台任务继续跑
./rust/target/release/watchdawg status     # 查看剩余时间、电量、SoC 温度
./rust/target/release/watchdawg off        # 提前结束并恢复休眠
```

## 用法

```text
watchdawg on [分钟]   启用合盖保持唤醒（默认 120 分钟），需要 sudo 密码一次
watchdawg off         立即关闭并恢复休眠（别名：disarm）
watchdawg status      查看当前状态、剩余时间、温度与阈值
watchdawg status --json   输出机器可读状态（供面板或脚本使用）
watchdawg help        显示帮助（别名：-h / --help）
```

示例：

```bash
WATCHDOG_BATTERY_FLOOR=30 ./rust/target/release/watchdawg on 240   # 电量保护线 30%，会话 240 分钟
WATCHDOG_CHECK_INTERVAL=30 ./rust/target/release/watchdawg on      # 每 30 秒检查一次
WATCHDOG_TEMP_LIMIT=90 ./rust/target/release/watchdawg on          # SoC 过热阈值 90°C
WATCHDOG_TEMP_STREAK=2 ./rust/target/release/watchdawg on          # 连续 2 次超阈即触发
```

## 配置

全部为可选环境变量：

| 变量 | 默认值 | 含义 |
|---|---|---|
| `WATCHDOG_BATTERY_FLOOR` | `20` | 电池供电时低于此电量自动恢复休眠 |
| `WATCHDOG_DEFAULT_MINUTES` | `120` | 不传分钟数时的默认会话时长 |
| `WATCHDOG_CHECK_INTERVAL` | `60` | 看门狗检查间隔（秒） |
| `WATCHDOG_TEMP_LIMIT` | `95` | SoC 热点温度阈值（°C） |
| `WATCHDOG_TEMP_STREAK` | `3` | 连续超阈次数才触发 |
| `WATCHDOG_BATT_TEMP_LIMIT` | `45` | 电池温度阈值（°C），辅助判据 |
| `WATCHDOG_SMC_TOOL` | `/usr/libexec/smcDiagnose` | SMC 读数工具路径 |
| `WATCHDOG_STATE_DIR` | `~/.看门狗` | 状态、PID 与日志目录 |
| `WATCHDOG_PMSET_TOOL` | `pmset` | pmset 路径，仅供测试替换（测试套件用它做 mock） |

状态与日志位于 `~/.看门狗/`（`session`、`watchdog.pid`、`watchdog.log`）。

## 工作原理

- `on`：写入会话状态（截止时间、电量保护线）→ `sudo pmset -a disablesleep 1` → 以 root 启动看门狗（`sudo watchdawg __watchdog …`，所有配置通过命令行参数显式传入，因为 sudo 会重置 `HOME` 与环境变量）。
- 看门狗：每 `CHECK_INTERVAL` 秒检查截止时间、供电来源与电量、SoC 热点温度；任一条件触发即执行 `pmset -a disablesleep 0`、清理 session/pid 并记录原因（如 `overheat: ... disarming`）。
- `off`：通知看门狗恢复休眠，并显式确保 `disablesleep 0`。

## 过热保护

Apple Silicon 上 `pmset -g therm` 只有 `Note: No ... recorded`，`powermetrics` 需要 root 且 macOS 27 没有 smc 采样器。因此温度从 `/usr/libexec/smcDiagnose` 读取（普通用户即可执行，输出为 CSV 形式 SMC 键值）。

用到的键：

- `TCMz` / `Tp0E` — SoC 热点温度
- `TCMb` — CPU 集群温度
- `TC10`–`TC53` — 各 CPU 核心簇温度
- 以上取最大值作为热点温度
- `TB0T` / `TG0B` — 电池温度，辅助判据

阈值：SoC 热点连续 3 次 ≥ 95°C（默认每 60 秒一次）；SoC 读不到时，电池温度连续 3 次 ≥ 45°C 触发。

已知限制：

- **Apple Silicon 读不到风扇转速**（`F0Ac`/`F1Ac` 恒为 0），仅记录不用于判定。
- **`smcDiagnose` 是未公开的系统工具**。缺失或输出变化时，每次检查记 `thermal: SMC unreadable`，`status` 显示过热保护不可用；超时与电量保护仍然有效。
- 温度是 SoC 内部传感器读数，不是机身表面温度。

## 状态面板

```bash
cd server && bun install && bun run build     # 仅修改 web/src 后需要
make build-server
./server/bin/watchdawg-web                    # 打开 http://127.0.0.1:8787/
```

Go 服务内嵌 `server/web/dist`，只监听回环地址，且只读：每次请求调用 `watchdawg status --json` 读取日志，不会执行 pmset。

## 安全底线

- 合盖运行时务必把笔记本放在**硬质、平整、通风**的桌面或支架上。
- **切勿**放进背包、盖毯子或软质表面。
- `disablesleep` **跨重启保留**。重启后先运行 `watchdawg status`；若显示残留，立即运行 `watchdawg off`。

## 构建与测试

```bash
make build          # Rust release 二进制、TS 前端包、Go 服务
make test           # cargo test（13 个单测）+ rust/tests/guards.sh（15 项 mock 保护逻辑检查）
cd server && ./node_modules/.bin/tsc --noEmit   # TypeScript 类型检查
```

保护逻辑集成测试用 mock 替换 `pmset` 与 SMC 工具，不需要 sudo/root，也不会改动真实休眠设置。覆盖：超时、SoC 过热连击、电池温度过热、电池供电低电量、插电低电量（不触发）、SMC 不可读（记日志且不误触发）、SIGTERM 清理。

## FAQ

**Intel 能用吗？** 面向 Apple Silicon 设计（过热读数使用 Apple Silicon SMC 键），Intel 未测试。
**`status` 显示过热保护不可用？** `/usr/libexec/smcDiagnose` 缺失或输出变化。超时与电量保护仍然有效，可检查 `WATCHDOG_SMC_TOOL`。
**会话进行中重启会怎样？** 看门狗进程已不在，`disablesleep` 可能仍为 1；`status` 会报告残留，`off` 可恢复。
**需要守护进程或登录项吗？** 不需要，除了本仓库文件不安装任何东西。

## 贡献

欢迎 Issue 与 PR。保持命令行契约与日志文案兼容，PR 前运行 `make test`，不要提交状态文件或日志。贡献按 MIT 许可。

## 许可

[MIT](LICENSE) © 2026 heyMerlin

## 致谢

- 灵感来自商业软件 Clamshell.app 以及经典的 `caffeinate` / `pmset disablesleep` 用法。
- 苹果 `smcDiagnose` 工具让普通用户也能读取 SoC 温度，无需第三方 kext。
