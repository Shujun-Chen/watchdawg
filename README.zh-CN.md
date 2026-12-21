# Watchdawg 看门狗

**让 MacBook 合盖后保持唤醒，后台任务继续跑；内置看门狗，到时间、电量过低或 SoC 过热时自动恢复休眠。**

[English](README.md) | 中文

<p align="center">
  <a href="https://github.com/Shujun-Chen/watchdawg"><img src="https://img.shields.io/badge/language-Bash-4EAA25?style=flat-square&logo=gnubash" alt="Bash"></a>
  <a href="https://github.com/Shujun-Chen/watchdawg"><img src="https://img.shields.io/badge/platform-macOS%2026%2B%20(Apple%20Silicon)-blue?style=flat-square&logo=apple" alt="macOS 26+ Apple Silicon"></a>
  <a href="https://github.com/Shujun-Chen/watchdawg/blob/main/LICENSE"><img src="https://img.shields.io/badge/license-MIT-green?style=flat-square" alt="MIT License"></a>
  <a href="https://github.com/Shujun-Chen/watchdawg"><img src="https://img.shields.io/badge/dependencies-none-lightgrey?style=flat-square" alt="无依赖"></a>
  <a href="https://github.com/Shujun-Chen/watchdawg"><img src="https://img.shields.io/github/stars/Shujun-Chen/watchdawg?style=flat-square&logo=github" alt="GitHub stars"></a>
  <a href="https://github.com/Shujun-Chen/watchdawg/commits/main"><img src="https://img.shields.io/github/last-commit/Shujun-Chen/watchdawg?style=flat-square" alt="最后提交"></a>
</p>

> 仓库名：**watchdawg**（中文名「看门狗」对应到这里）。脚本文件名仍是 `看门狗`。

## 目录

- [为什么需要 Watchdawg](#为什么需要-watchdawg)
- [特性](#特性)
- [安装](#安装)
- [快速开始](#快速开始)
- [用法](#用法)
- [配置](#配置)
- [工作原理](#工作原理)
- [过热保护](#过热保护)
- [安全底线](#安全底线)
- [FAQ](#faq)
- [Roadmap](#roadmap)
- [贡献](#贡献)
- [许可](#许可)
- [致谢](#致谢)

## 为什么需要 Watchdawg

macOS 默认合盖就强制休眠，`caffeinate` 挡不住。真正的开关是 `pmset -a disablesleep 1`，但它有两个坑：需要 `sudo`，而且跨重启保留——忘了关、把机器塞进包里就会过热。

Watchdawg 把这个开关包成一个有期限的会话，配一个以 root 运行的看门狗进程。会话结束（超时、电池供电且电量过低、SoC 温度过高）时自动执行 `disablesleep 0` 并清理状态，且不需要你再输一次密码。

它只有一个自包含的 Bash 脚本，除 macOS 自带的工具（`pmset`、`sudo`、`nohup`、`awk`、`ps`，以及测温用的 `/usr/libexec/smcDiagnose`）外没有任何依赖，也不联网。

## 特性

- ⏱ **限时会话**：`on [分钟]`，默认 120 分钟；到点看门狗自动恢复休眠。
- 🔋 **低电量保护**：电池供电时电量低于 20%（可调）自动恢复休眠，避免耗尽。
- 🌡 **过热保护**：通过系统自带的 `/usr/libexec/smcDiagnose` 读取 SoC 热点温度，连续 3 次检查 ≥ 95°C（可调）自动恢复休眠；电池温度 ≥ 45°C 作为辅助判据。
- 🔒 **无需二次输密码**：看门狗以 root 运行，自动恢复休眠时不用再 `sudo`。
- 🧹 **重启残留检测**：如果 `disablesleep` 仍为开启但看门狗不在运行（比如重启残留），`status` 会给出警告并提示用 `off` 恢复。
- 🚨 **不假装正常**：读不到 SMC 温度时，每次检查都会往日志写 `thermal: SMC unreadable`，`status` 直接显示过热保护不可用。
- 📴 **离线、零安装**：纯 bash 3.2，不装包、不驻留 launchd 守护进程。

## 安装

环境要求：

- Apple Silicon Mac（M 系列），macOS 26 及以上（过热保护在 macOS 27 上实测可用）
- 系统自带 `bash` 3.2、`pmset`、`sudo`、`nohup`、`awk`、`ps`，无需安装任何东西
- 每次 `on` 需要输入一次 `sudo` 密码（看门狗本身以 root 运行）
- 测温依赖系统自带的 `/usr/libexec/smcDiagnose`

```bash
git clone https://github.com/Shujun-Chen/watchdawg.git
cd watchdawg
chmod +x 看门狗        # 如果可执行位丢了
./看门狗 status
```

可选——把它放进 `PATH`：

```bash
ln -s "$(pwd)/看门狗" /usr/local/bin/看门狗
```

## 快速开始

```bash
./看门狗 on 90      # 启用 90 分钟（需要输一次 sudo 密码）
# 合盖，让后台任务继续跑
./看门狗 status      # 查看剩余时间、电量保护线、SoC 温度
./看门狗 off         # 提前结束并恢复休眠
```

## 用法

```text
看门狗 on [分钟]   启用合盖保持唤醒，默认 120 分钟；需 sudo 密码一次
看门狗 off         立即关闭并恢复休眠（别名：disarm）
看门狗 status      查看当前状态、剩余时间、温度与阈值
看门狗 help        显示帮助（别名：-h、--help）
```

示例：

```bash
WATCHDOG_BATTERY_FLOOR=30 ./看门狗 on 240   # 电量保护线 30%，时长 240 分钟
WATCHDOG_CHECK_INTERVAL=30 ./看门狗 on      # 每 30 秒检查一次
WATCHDOG_TEMP_LIMIT=90 ./看门狗 on          # SoC 过热阈值改成 90°C
WATCHDOG_TEMP_STREAK=2 ./看门狗 on          # 连续 2 次超阈即触发
```

## 配置

所有设置都是可选的环境变量：

| 环境变量 | 默认值 | 含义 |
|---|---|---|
| `WATCHDOG_BATTERY_FLOOR` | `20` | 电池供电时低于此百分比自动恢复休眠 |
| `WATCHDOG_DEFAULT_MINUTES` | `120` | 不传分钟数时 `on` 的默认时长 |
| `WATCHDOG_CHECK_INTERVAL` | `60` | 看门狗检查间隔（秒） |
| `WATCHDOG_TEMP_LIMIT` | `95` | SoC 热点温度阈值（°C） |
| `WATCHDOG_TEMP_STREAK` | `3` | 连续多少次超阈才触发 |
| `WATCHDOG_BATT_TEMP_LIMIT` | `45` | 电池温度阈值（°C），辅助判据 |
| `WATCHDOG_SMC_TOOL` | `/usr/libexec/smcDiagnose` | SMC 读数工具路径 |
| `WATCHDOG_STATE_DIR` | `~/.看门狗` | 会话、pid 与日志文件所在目录 |

状态与日志存放在 `~/.看门狗/`（`session`、`watchdog.pid`、`watchdog.log`）。

## 工作原理

- `on`：写会话状态（截止时间、电量保护线）→ `sudo pmset -a disablesleep 1` → 以 root 启动看门狗。
- 看门狗：每 `CHECK_INTERVAL` 秒检查截止时间、供电方式与电量、SoC 热点温度；任一条件触发就执行 `pmset -a disablesleep 0`，删除 session 与 pid 文件，并在日志里写原因（如 `overheat: ... disarming`）。
- `off`：通知看门狗恢复休眠，并再次显式确保 `disablesleep 0`。
- 相比直接跑 `sudo pmset -a disablesleep 1`：会话有期限、会自动收尾，忘记关也不会让机器一直不睡。

## 过热保护

在 Apple Silicon 上 `pmset -g therm` 只输出 `Note: No ... recorded`，没有任何数值——热压力等级是 Intel 机型才有的接口。`powermetrics` 需要 root，且 macOS 27 上已没有 `smc` 采样器，其 `thermal` 输出也只是压力状态而非温度数值。

因此 Watchdawg 用系统自带的 `/usr/libexec/smcDiagnose` 测温：普通用户即可执行，一次调用约 1 秒，导出 2112 个 SMC 键，其中 246 个是实时温度值。用到的键：

- `TCMz` / `Tp0E`：SoC 最高热点温度
- `TCMb`：CPU 集群温度
- `TC10`–`TC53`：20 个 CPU 核心簇温度
- 以上取最大值作为热点温度
- `TB0T` / `TG0B`：电池温度，辅助判据

阈值：SoC 热点 ≥ 95°C 连续 3 次检查（默认每 60 秒一次）；电池 ≥ 45°C 连续 3 次，作为 SoC 温度读不到时的兜底。

已知局限：

- **Apple Silicon 上读不到风扇转速**（满载时 `F0Ac`/`F1Ac` 仍为 0，`F0Tg` 也为 0），所以 RPM 只记日志，不参与判断。
- **`smcDiagnose` 是未公开的系统工具**，苹果可能在未来的 macOS 版本里改掉或删掉它。Watchdawg 对此做了防御：读不到温度时每次检查都写 `thermal: SMC unreadable`，`status` 显示过热保护不可用。升级 macOS 后建议跑一次 `./看门狗 status` 确认还能读到温度。
- 温度读数是 SoC 内部传感器，不等于机身表面温度——物理摆放仍是第一道防线。

## 安全底线

- 合盖运行务必放在**硬质、平整、通风**的桌面或立式支架上。
- **绝对不要**放进背包、被窝或软垫上——散热口被堵，重负载会迅速升温。
- 长时间或重负载任务（渲染、编译）建议开盖，或确保通风良好。
- `disablesleep` 跨重启保留。重启后如果没启用却依然合盖不睡，运行 `./看门狗 status`，若提示重启残留，立刻 `./看门狗 off`。

## FAQ

**Intel Mac 能用吗？** 面向 Apple Silicon 设计（测温使用 Apple Silicon 的 SMC 键），Intel 机型未测试。
**为什么 `status` 显示过热保护不可用？** `/usr/libexec/smcDiagnose` 不存在或输出变了（比如升级 macOS 之后）。超时和电量两层保护仍然有效，只是不用温度判据；可以检查 `WATCHDOG_SMC_TOOL`。
**放包里会过热吗？** 不要这么做。过热保护读的是 SoC 内部传感器，感知不到散热口被堵或机身表面温度；物理摆放才是第一道防线。
**会话进行中重启了怎么办？** 看门狗进程没了，但 `disablesleep` 可能还是 1；`status` 会提示重启残留，`off` 可以恢复。
**需要装守护进程或登录项吗？** 不需要，它就是一个普通脚本，除了 clone 下来的文件什么都不装。

## Roadmap

以下只是想法，不是承诺：

- [ ] 可选的英文脚本文件别名
- [ ] 可配置的日志保留策略
- [ ] 为未来 macOS 版本增加 SMC 键回退

## 贡献

欢迎提 Issue 和 PR。改动必须保持 bash 3.2 兼容、不引入网络访问和依赖，并在 Apple Silicon 上用 `./看门狗 status` 与 `./看门狗 help` 验证过。贡献按 MIT 许可授权。

## 许可

[MIT](LICENSE) © 2026 heyMerlin

## 致谢

- 灵感来自商业软件 Clamshell.app 以及 `caffeinate` / `pmset disablesleep` 的经典用法。
- 苹果自带的 `smcDiagnose` 工具，让不装第三方 kext 也能读到 SoC 温度。
