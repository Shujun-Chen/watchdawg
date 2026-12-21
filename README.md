# Watchdawg 看门狗

**Keep a MacBook awake with the lid closed — with a watchdog that automatically restores sleep on timeout, low battery, or overheating.**

让 MacBook 合盖后保持唤醒、后台任务继续跑；内置看门狗，到时间、电量过低或 SoC 过热时自动恢复休眠。

<p align="center">
  <a href="https://github.com/Shujun-Chen/watchdawg"><img src="https://img.shields.io/badge/Rust-1.80%2B-000000?style=flat-square&logo=rust" alt="Rust"></a>
  <a href="https://github.com/Shujun-Chen/watchdawg"><img src="https://img.shields.io/badge/Go-1.22%2B-00ADD8?style=flat-square&logo=go" alt="Go"></a>
  <a href="https://github.com/Shujun-Chen/watchdawg"><img src="https://img.shields.io/badge/TypeScript-5.x-3178C6?style=flat-square&logo=typescript" alt="TypeScript"></a>
  <a href="https://github.com/Shujun-Chen/watchdawg"><img src="https://img.shields.io/badge/platform-macOS%2026%2B%20(Apple%20Silicon)-blue?style=flat-square&logo=apple" alt="macOS 26+ Apple Silicon"></a>
  <a href="https://github.com/Shujun-Chen/watchdawg/blob/main/LICENSE"><img src="https://img.shields.io/badge/license-MIT-green?style=flat-square" alt="MIT License"></a>
  <a href="https://github.com/Shujun-Chen/watchdawg/commits/main"><img src="https://img.shields.io/github/last-commit/Shujun-Chen/watchdawg?style=flat-square" alt="Last commit"></a>
</p>

English | [中文](README.zh-CN.md)

> Repository name: **watchdawg** (the Chinese name 看门狗 maps here). The CLI binary is `watchdawg`.

## Table of Contents

- [Why Watchdawg](#why-watchdawg)
- [Architecture](#architecture)
- [Features](#features)
- [Installation](#installation)
- [Quick Start](#quick-start)
- [Usage](#usage)
- [Configuration](#configuration)
- [How it works](#how-it-works)
- [Overheat protection](#overheat-protection)
- [Dashboard](#dashboard)
- [Safety notes](#safety-notes)
- [Building and testing](#building-and-testing)
- [FAQ](#faq)
- [Contributing](#contributing)
- [License](#license)
- [Acknowledgements](#acknowledgements)

## Why Watchdawg

macOS forces a laptop to sleep when you close the lid. `caffeinate` cannot stop that. The real switch is `pmset -a disablesleep 1`, which has two problems: it needs `sudo`, and it persists across reboots — forget to turn it off, put the machine in a bag, and it overheats.

Watchdawg wraps that switch in a time-limited session with a root watchdog process. When the session ends — by timeout, by low battery on battery power, or by high SoC temperature — it sets `disablesleep 0` and cleans up, without asking for your password again.

## Architecture

| Part | Language | Role |
|---|---|---|
| `rust/` | Rust | The core: CLI (`on` / `off` / `status` / `help`), the root watchdog loop, pmset / battery / SMC inspection, all safety decisions |
| `server/` | Go | Optional read-only status dashboard: `watchdawg-web` serves the embedded frontend and exposes `/api/status` + `/api/log` by invoking `watchdawg status --json` |
| `server/web/` | TypeScript | Dashboard frontend (`src/main.ts`, bundled to `dist/app.js`) |

The CLI contract, environment variables, state files and log messages are the same as the earlier single-file version. The macOS system tools (`pmset`, `ps`, `/usr/libexec/smcDiagnose`) are called directly by the Rust binary; no cgo or Objective-C bridge is needed because these are all command-line tools.

## Features

- ⏱ **Timed sessions** — `on [minutes]`, default 120 minutes; the watchdog restores sleep automatically when time is up.
- 🔋 **Low-battery guard** — on battery power, restores sleep when charge drops below 20% (configurable), so the battery is not drained.
- 🌡 **Overheat guard** — reads SoC hotspot temperature via the system `/usr/libexec/smcDiagnose` tool and restores sleep when it stays at or above 95°C for 3 consecutive checks (configurable); battery temperature ≥ 45°C is a secondary trigger.
- 🔒 **No second password prompt** — the watchdog runs as root, so automatic sleep restoration does not need `sudo` again.
- 🧹 **Stale-state detection** — `status` warns if `disablesleep` is still on while no watchdog is running (e.g. left over after a reboot) and tells you how to turn it off.
- 🚨 **Honest failure mode** — if SMC temperature cannot be read, it never silently pretends everything is fine: each check logs `thermal: SMC unreadable` and `status` shows overheat protection as unavailable.
- 📊 **Optional dashboard** — a small local web page shows remaining time, battery, temperatures, thresholds and the recent log.
- 📴 **No network access** — the CLI never opens a socket; the dashboard listens on loopback only.

## Installation

Requirements:

- Apple Silicon Mac (M series), macOS 26 or later (overheat protection tested on macOS 27)
- Rust toolchain (`cargo`) to build the core; Go 1.22+ and Bun only for the optional dashboard
- `sudo` access once per `on` command (the watchdog itself runs as root)
- `/usr/libexec/smcDiagnose` (bundled with the system) for temperature readings

```bash
git clone https://github.com/Shujun-Chen/watchdawg.git
cd watchdawg
make build            # Rust core + dashboard (optional parts: make build-rust)
./rust/target/release/watchdawg status
```

Optional — put it on your `PATH`:

```bash
make install          # copies the binary to ~/.local/bin/watchdawg
```

## Quick Start

```bash
./rust/target/release/watchdawg on 90      # keep awake for 90 minutes (asks for sudo password once)
# close the lid and let the background job run
./rust/target/release/watchdawg status     # see remaining time, battery line, SoC temperature
./rust/target/release/watchdawg off        # end early and restore normal sleep
```

## Usage

```text
watchdawg on [minutes]   enable lid-closed wake, default 120 minutes; needs sudo once
watchdawg off            disable immediately and restore sleep (alias: disarm)
watchdawg status         show current state, remaining time, temperature and thresholds
watchdawg status --json  machine-readable status for the dashboard or scripts
watchdawg help           show help (aliases: -h, --help)
```

Examples:

```bash
WATCHDOG_BATTERY_FLOOR=30 ./rust/target/release/watchdawg on 240   # battery guard at 30%, session of 240 minutes
WATCHDOG_CHECK_INTERVAL=30 ./rust/target/release/watchdawg on      # check every 30 seconds
WATCHDOG_TEMP_LIMIT=90 ./rust/target/release/watchdawg on          # SoC overheat threshold at 90°C
WATCHDOG_TEMP_STREAK=2 ./rust/target/release/watchdawg on          # trigger after 2 consecutive over-threshold checks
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
| `WATCHDOG_PMSET_TOOL` | `pmset` | pmset binary; override only for tests (the test suite mocks it) |

State and logs live in `~/.看门狗/` (`session`, `watchdog.pid`, `watchdog.log`).

## How it works

- `on`: writes the session state (deadline, battery floor) → `sudo pmset -a disablesleep 1` → starts the watchdog as root (`sudo watchdawg __watchdog …`, all settings passed as arguments because sudo resets `HOME` and environment variables).
- Watchdog: every `CHECK_INTERVAL` seconds checks the deadline, power source and charge, and SoC hotspot temperature. If any condition fires it runs `pmset -a disablesleep 0`, removes session and pid files, and logs the reason (e.g. `overheat: ... disarming`).
- `off`: signals the watchdog to restore sleep, and explicitly ensures `disablesleep 0`.
- Compared with running `sudo pmset -a disablesleep 1` directly, the session is time-limited and automatically cleaned up.

## Overheat protection

On Apple Silicon, `pmset -g therm` prints only `Note: No ... recorded` lines. `powermetrics` needs root and on macOS 27 has no `smc` sampler. So Watchdawg reads temperatures from `/usr/libexec/smcDiagnose`, a system diagnostic tool that runs as a normal user and dumps SMC keys as CSV.

Keys used:

- `TCMz` / `Tp0E` — SoC hotspot temperature
- `TCMb` — CPU cluster temperature
- `TC10`–`TC53` — CPU core cluster sensors
- the maximum of the above is the hotspot value
- `TB0T` / `TG0B` — battery temperature, secondary criterion

Thresholds: SoC hotspot ≥ 95°C for 3 consecutive checks (default every 60 s). Battery ≥ 45°C for 3 consecutive checks as a fallback when SoC temperature is unavailable.

Known limits:

- **Fan speed is not readable on Apple Silicon** (`F0Ac`/`F1Ac` stay 0 even under full load), so RPM is logged only and never used as a trigger.
- **`smcDiagnose` is an undocumented system tool.** If it is missing or its output changes, every check logs `thermal: SMC unreadable` and `status` reports overheat protection as unavailable; the timeout and battery guards still work.
- Temperature is an internal SoC sensor, not the chassis surface temperature.

## Dashboard

```bash
cd server && bun install && bun run build     # only when changing web/src
make build-server
./server/bin/watchdawg-web                    # http://127.0.0.1:8787/
```

The Go server embeds `server/web/dist` and runs on loopback. It is read-only: it shells out to `watchdawg status --json` for every request and reads the watchdog log. It never runs pmset.

## Safety notes

- When running lid-closed, place the laptop on a **hard, flat, ventilated** desk or stand.
- **Never** put it in a backpack, under a blanket, or on a soft surface.
- `disablesleep` **persists across reboots**. After a restart run `watchdawg status`; if it reports a stale state, run `watchdawg off` immediately.

## Building and testing

```bash
make build          # Rust release binary, TS bundle, Go server
make test           # cargo test (13 unit tests) + rust/tests/guards.sh (15 mock-driven guard checks)
cd server && ./node_modules/.bin/tsc --noEmit   # TypeScript type check
```

The guard integration test replaces `pmset` and the SMC tool with mocks, so it needs neither sudo nor root and never changes real sleep settings. It covers timeout, SoC overheat streak, battery-temperature overheat, low battery on battery power, low battery on AC (ignored), SMC unreadable (logged, no false trigger) and SIGTERM cleanup.

## FAQ

**Does it work on Intel Macs?** It is designed for Apple Silicon (overheat readings use Apple Silicon SMC keys); Intel behaviour is not tested.
**Why does `status` say overheat protection is unavailable?** `/usr/libexec/smcDiagnose` is missing or its output changed. The timeout and battery guards still work; check `WATCHDOG_SMC_TOOL`.
**What if I reboot while a session is active?** The watchdog process is gone, `disablesleep` may still be 1. `status` reports a stale state and `off` resets it.
**Does it need a daemon or login item?** No. Nothing is installed except the files you clone.

## Contributing

Issues and pull requests are welcome. Keep the CLI contract and log messages compatible, run `make test` before opening a PR, and never commit state files or logs. Contributions are licensed under MIT.

## License

[MIT](LICENSE) © 2026 heyMerlin

## Acknowledgements

- Inspired by the commercial Clamshell.app and the classic `caffeinate` / `pmset disablesleep` workflow.
- Apple's `smcDiagnose` tool for SoC temperature readings without third-party kexts.
