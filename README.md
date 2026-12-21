# Watchdawg 看门狗

**Keep a MacBook awake with the lid closed — with a watchdog that automatically restores sleep on timeout, low battery, or overheating.**

让 MacBook 合盖后保持唤醒、后台任务继续跑；内置看门狗，到时间、电量过低或 SoC 过热时自动恢复休眠。

<p align="center">
  <a href="https://github.com/Shujun-Chen/watchdawg"><img src="https://img.shields.io/badge/language-Bash-4EAA25?style=flat-square&logo=gnubash" alt="Bash"></a>
  <a href="https://github.com/Shujun-Chen/watchdawg"><img src="https://img.shields.io/badge/platform-macOS%2026%2B%20(Apple%20Silicon)-blue?style=flat-square&logo=apple" alt="macOS 26+ Apple Silicon"></a>
  <a href="https://github.com/Shujun-Chen/watchdawg/blob/main/LICENSE"><img src="https://img.shields.io/badge/license-MIT-green?style=flat-square" alt="MIT License"></a>
  <a href="https://github.com/Shujun-Chen/watchdawg"><img src="https://img.shields.io/badge/dependencies-none-lightgrey?style=flat-square" alt="No dependencies"></a>
  <a href="https://github.com/Shujun-Chen/watchdawg"><img src="https://img.shields.io/github/stars/Shujun-Chen/watchdawg?style=flat-square&logo=github" alt="GitHub stars"></a>
  <a href="https://github.com/Shujun-Chen/watchdawg/commits/main"><img src="https://img.shields.io/github/last-commit/Shujun-Chen/watchdawg?style=flat-square" alt="Last commit"></a>
</p>

English | [中文](README.zh-CN.md)

> Repository name: **watchdawg** (the Chinese name 看门狗 maps here). The script itself is named `看门狗`.

## Table of Contents

- [Why Watchdawg](#why-watchdawg)
- [Features](#features)
- [Installation](#installation)
- [Quick Start](#quick-start)
- [Usage](#usage)
- [Configuration](#configuration)
- [How it works](#how-it-works)
- [Overheat protection](#overheat-protection)
- [Safety notes](#safety-notes)
- [FAQ](#faq)
- [Roadmap](#roadmap)
- [Contributing](#contributing)
- [License](#license)
- [Acknowledgements](#acknowledgements)

## Why Watchdawg

macOS forces a laptop to sleep when you close the lid. `caffeinate` cannot stop that. The real switch is `pmset -a disablesleep 1`, which has two problems: it needs `sudo`, and it persists across reboots — forget to turn it off, put the machine in a bag, and it overheats.

Watchdawg wraps that switch in a time-limited session with a root watchdog process. When the session ends — by timeout, by low battery on battery power, or by high SoC temperature — it sets `disablesleep 0` and cleans up, without asking for your password again.

It is a single self-contained Bash script with no dependencies beyond the tools macOS ships with (`pmset`, `sudo`, `nohup`, `awk`, `ps`, and `/usr/libexec/smcDiagnose` for temperature), and it does not use the network.

## Features

- ⏱ **Timed sessions** — `on [minutes]`, default 120 minutes; the watchdog restores sleep automatically when time is up.
- 🔋 **Low-battery guard** — on battery power, restores sleep when charge drops below 20% (configurable), so the battery is not drained.
- 🌡 **Overheat guard** — reads SoC hotspot temperature via the system `/usr/libexec/smcDiagnose` tool and restores sleep when it stays at or above 95°C for 3 consecutive checks (configurable); battery temperature ≥ 45°C is a secondary trigger.
- 🔒 **No second password prompt** — the watchdog runs as root, so automatic sleep restoration does not need `sudo` again.
- 🧹 **Stale-state detection** — `status` warns if `disablesleep` is still on while no watchdog is running (e.g. left over after a reboot) and tells you how to turn it off.
- 🚨 **Honest failure mode** — if SMC temperature cannot be read, it never silently pretends everything is fine: each check logs `thermal: SMC unreadable` and `status` shows overheat protection as unavailable.
- 📴 **Offline, zero install** — pure bash 3.2, no package manager, no background service or launchd daemon.

## Installation

Requirements:

- Apple Silicon Mac (M series), macOS 26 or later (overheat protection tested on macOS 27)
- System `bash` 3.2, `pmset`, `sudo`, `nohup`, `awk`, `ps` — nothing to install
- `sudo` access once per `on` command (the watchdog itself runs as root)
- `/usr/libexec/smcDiagnose` (bundled with the system) for temperature readings

```bash
git clone https://github.com/Shujun-Chen/watchdawg.git
cd watchdawg
chmod +x 看门狗        # if the executable bit was lost
./看门狗 status
```

Optional — put it on your `PATH`:

```bash
ln -s "$(pwd)/看门狗" /usr/local/bin/看门狗
```

## Quick Start

```bash
./看门狗 on 90      # keep awake for 90 minutes (asks for sudo password once)
# close the lid and let the background job run
./看门狗 status      # see remaining time, battery line, SoC temperature
./看门狗 off         # end early and restore normal sleep
```

## Usage

```text
看门狗 on [minutes]   enable lid-closed wake, default 120 minutes; needs sudo once
看门狗 off            disable immediately and restore sleep (alias: disarm)
看门狗 status         show current state, remaining time, temperature and thresholds
看门狗 help           show help (aliases: -h, --help)
```

Examples:

```bash
WATCHDOG_BATTERY_FLOOR=30 ./看门狗 on 240   # battery guard at 30%, session of 240 minutes
WATCHDOG_CHECK_INTERVAL=30 ./看门狗 on      # check every 30 seconds
WATCHDOG_TEMP_LIMIT=90 ./看门狗 on          # SoC overheat threshold at 90°C
WATCHDOG_TEMP_STREAK=2 ./看门狗 on          # trigger after 2 consecutive over-threshold checks
```

## Configuration

All settings are optional environment variables:

| Variable | Default | Meaning |
|---|---|---|
| `WATCHDOG_BATTERY_FLOOR` | `20` | Battery percentage below which sleep is restored (battery power only) |
| `WATCHDOG_DEFAULT_MINUTES` | `120` | Default session length when `on` is called without a number |
| `WATCHDOG_CHECK_INTERVAL` | `60` | Watchdog check interval in seconds |
| `WATCHDOG_TEMP_LIMIT` | `95` | SoC hotspot threshold in °C |
| `WATCHDOG_TEMP_STREAK` | `3` | Consecutive over-threshold checks before disarming |
| `WATCHDOG_BATT_TEMP_LIMIT` | `45` | Battery temperature threshold in °C (secondary trigger) |
| `WATCHDOG_SMC_TOOL` | `/usr/libexec/smcDiagnose` | Path to the SMC reading tool |
| `WATCHDOG_STATE_DIR` | `~/.看门狗` | Directory for session, pid and log files |

State and logs live in `~/.看门狗/` (`session`, `watchdog.pid`, `watchdog.log`).

## How it works

- `on`: writes the session state (deadline, battery floor) → `sudo pmset -a disablesleep 1` → starts the watchdog as root.
- Watchdog: every `CHECK_INTERVAL` seconds checks the deadline, power source and charge, and SoC hotspot temperature. If any condition fires it runs `pmset -a disablesleep 0`, removes session and pid files, and logs the reason (e.g. `overheat: ... disarming`).
- `off`: signals the watchdog to restore sleep, and explicitly ensures `disablesleep 0`.
- Compared with running `sudo pmset -a disablesleep 1` directly, the session is time-limited and automatically cleaned up, so forgetting about it does not leave the machine unable to sleep.

## Overheat protection

On Apple Silicon, `pmset -g therm` prints only `Note: No ... recorded` lines — thermal pressure levels are an Intel-only interface. `powermetrics` needs root and on macOS 27 has no `smc` sampler; its `thermal` output is a pressure state, not a number.

So Watchdawg reads temperatures from `/usr/libexec/smcDiagnose`, a system diagnostic tool that runs as a normal user, takes about a second per call, and dumps 2112 SMC keys of which 246 are live temperature readings. Keys used:

- `TCMz` / `Tp0E` — SoC hotspot temperature
- `TCMb` — CPU cluster temperature
- `TC10`–`TC53` — 20 CPU core cluster sensors
- the maximum of the above is the hotspot value
- `TB0T` / `TG0B` — battery temperature, secondary criterion

Thresholds: SoC hotspot ≥ 95°C for 3 consecutive checks (default every 60 s). Battery ≥ 45°C for 3 consecutive checks as a fallback when SoC temperature is unavailable.

Known limits:

- **Fan speed is not readable on Apple Silicon** (`F0Ac`/`F1Ac` stay 0 even under full load, `F0Tg` is 0), so RPM is logged only and never used as a trigger.
- **`smcDiagnose` is an undocumented system tool.** Apple may change or remove it. Watchdawg handles that defensively: it logs `thermal: SMC unreadable` on every check and `status` reports overheat protection as unavailable. After a macOS upgrade, run `./看门狗 status` to confirm temperature readings still work.
- Temperature is an internal SoC sensor, not the chassis surface temperature — physical placement is still the first line of defence.

## Safety notes

- When running lid-closed, place the laptop on a **hard, flat, ventilated** desk or stand.
- **Never** put it in a backpack, under a blanket, or on a soft surface — blocked vents cause rapid heating under load.
- For long or heavy workloads (rendering, compiling), keep the lid open or ensure good airflow.
- `disablesleep` **persists across reboots**. If after a restart the machine stays awake with the lid closed, run `./看门狗 status`; if it reports a stale state, run `./看门狗 off` immediately.

## FAQ

**Does it work on Intel Macs?** It is designed for Apple Silicon (overheat readings use Apple Silicon SMC keys); Intel behaviour is not tested.
**Why does `status` say overheat protection is unavailable?** `/usr/libexec/smcDiagnose` is missing or its output changed (for example after a macOS upgrade). The timeout and battery guards still work; temperature is simply not used. Check `WATCHDOG_SMC_TOOL`.
**Will the Mac overheat in my bag?** Do not do that. Watchdawg's overheat guard reads SoC sensors and cannot detect blocked vents or chassis temperature; physical placement is the first defence.
**What if I reboot while a session is active?** The watchdog process is gone, `disablesleep` may still be 1. `status` reports a stale state and `off` resets it.
**Does it need a daemon or login item?** No. It is a plain script; nothing is installed except the files you clone.

## Roadmap

Ideas, not commitments:

- [ ] Optional English alias for the script filename
- [ ] Configurable log retention
- [ ] Additional SMC key fallbacks for future macOS versions

## Contributing

Issues and pull requests are welcome. Changes must stay pure bash 3.2 compatible, must not add network access or dependencies, and should be tested with `./看门狗 status` and `./看门狗 help` on Apple Silicon. Contributions are licensed under MIT.

## License

[MIT](LICENSE) © 2026 heyMerlin

## Acknowledgements

- Inspired by the commercial Clamshell.app and the classic `caffeinate` / `pmset disablesleep` workflow.
- Apple's `smcDiagnose` tool for making SoC temperature readings accessible without third-party kexts.
