//! watchdawg — keep a MacBook awake with the lid closed, with a root watchdog
//! that restores sleep on timeout, low battery (on battery power) or overheating.

mod config;
mod daemon;
mod sys;

use config::{fmt_num, now, Config};
use std::env;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

fn usage(prog: &str, cfg: &Config) {
    println!("用法: {} <命令> [参数]", prog);
    println!();
    println!("命令:");
    println!("  on [分钟]   启用合盖保持唤醒（默认 {} 分钟），需 sudo 密码一次", cfg.default_minutes);
    println!("  off         立即关闭并恢复休眠");
    println!("  status      查看当前状态（--json 输出机器可读状态）");
    println!("  help        显示本帮助");
    println!();
    println!("环境变量（可选）:");
    println!("  WATCHDOG_BATTERY_FLOOR   电量保护线，默认 {}", cfg.battery_floor);
    println!("  WATCHDOG_DEFAULT_MINUTES 默认时长，默认 {}", cfg.default_minutes);
    println!("  WATCHDOG_CHECK_INTERVAL  看门狗检查间隔秒数，默认 {}", cfg.check_interval);
    println!("  WATCHDOG_TEMP_LIMIT      SoC 过热阈值（°C），默认 {}", fmt_num(cfg.temp_limit));
    println!("  WATCHDOG_TEMP_STREAK     连续超阈次数才触发，默认 {}", cfg.temp_streak);
    println!("  WATCHDOG_BATT_TEMP_LIMIT 电池过热阈值（°C），默认 {}", fmt_num(cfg.batt_temp_limit));
    println!("  WATCHDOG_SMC_TOOL        SMC 读数工具路径，默认 {}", cfg.smc_tool.display());
    println!("  WATCHDOG_STATE_DIR       状态与日志目录，默认 {}", cfg.state_dir.display());
    println!();
    println!("注意: disablesleep 设置跨重启保留。重启后请运行 '{} status' 检查，", prog);
    println!("      若显示\"重启残留\"请执行 '{} off'。合盖运行务必垫高、通风，勿放包内。", prog);
}

struct StatusData {
    disablesleep: String,
    pid: Option<i32>,
    remaining: Option<i64>,
    battery: Option<sys::BatteryInfo>,
    smc: Option<sys::SmcReading>,
    stale_warning: bool,
}

fn collect_status(cfg: &Config) -> StatusData {
    let disablesleep = sys::disablesleep_value(cfg);
    let pid = sys::watchdog_alive(cfg);
    let mut remaining = None;
    if pid.is_some() {
        if let Ok(text) = fs::read_to_string(cfg.session_file()) {
            if let Some(deadline) = text.split_whitespace().next().and_then(|s| s.parse::<i64>().ok()) {
                remaining = Some(deadline - now());
            }
        }
    }
    let battery = sys::battery_info(cfg);
    let smc = sys::smc_read(cfg);
    let stale_warning = disablesleep == "1" && pid.is_none();
    StatusData { disablesleep, pid, remaining, battery, smc, stale_warning }
}

fn print_status_text(prog: &str, cfg: &Config, d: &StatusData) {
    println!("disablesleep : {}", d.disablesleep);
    match d.pid {
        Some(pid) => {
            println!("看门狗       : 运行中 (PID {})", pid);
            if let Some(left) = d.remaining {
                if left > 0 {
                    println!("剩余时间     : {} 分 {} 秒", left / 60, left % 60);
                } else {
                    println!("剩余时间     : 已到期，等待看门狗恢复");
                }
            }
        }
        None => println!("看门狗       : 未运行"),
    }
    match &d.battery {
        Some(b) => println!("电池         : {}% ({})", b.percent, if b.on_ac { "插电" } else { "电池" }),
        None => println!("电池         : ?% (电池)"),
    }
    println!("电量保护线   : {}%（仅电池供电时生效）", cfg.battery_floor);
    match &d.smc {
        Some(r) => {
            println!("SoC 温度     : {:.1}°C（阈值 {}°C，连续 {} 次触发）", r.hot, fmt_num(cfg.temp_limit), cfg.temp_streak);
            println!("电池温度     : {:.1}°C（阈值 {}°C）", r.btemp, fmt_num(cfg.batt_temp_limit));
            println!("风扇转速     : {:.0} RPM", r.fan);
            println!("过热保护     : 启用（数据源 {}）", cfg.smc_tool.display());
        }
        None => {
            println!("SoC 温度     : 读取失败（{} 不可用）", cfg.smc_tool.display());
            println!("过热保护     : 不可用——请检查 {} 是否可执行", cfg.smc_tool.display());
        }
    }
    if d.stale_warning {
        println!("⚠️  警告：休眠已被禁用但看门狗未运行——重启残留！请执行 '{} off' 恢复。", prog);
    }
    println!("日志         : {}", cfg.log_file().display());
}

fn print_status_json(cfg: &Config, d: &StatusData) {
    let remaining = match d.remaining { Some(v) => format!("{}", v), None => "null".to_string() };
    let expired = matches!(d.remaining, Some(v) if v <= 0);
    let (pct, on_ac) = match &d.battery {
        Some(b) => (format!("{}", b.percent), b.on_ac.to_string()),
        None => ("null".to_string(), "null".to_string()),
    };
    let (readable, soc, btemp, fan) = match &d.smc {
        Some(r) => ("true".to_string(), format!("{:.1}", r.hot), format!("{:.1}", r.btemp), format!("{:.0}", r.fan)),
        None => ("false".to_string(), "null".to_string(), "null".to_string(), "null".to_string()),
    };
    println!(concat!(
        "{{\"disablesleep\":\"{}\",\"watchdogRunning\":{},\"pid\":{},\"remainingSeconds\":{},\"expired\":{},",
        "\"batteryPercent\":{},\"onAC\":{},\"batteryFloor\":{},\"tempLimit\":{},\"tempStreak\":{},",
        "\"battTempLimit\":{},\"smcTool\":\"{}\",\"smcReadable\":{},\"socTemp\":{},\"battTemp\":{},",
        "\"fanRpm\":{},\"staleWarning\":{},\"logFile\":\"{}\",\"stateDir\":\"{}\",\"defaultMinutes\":{},",
        "\"checkInterval\":{},\"now\":{}}}"
    ),
        json_escape(&d.disablesleep),
        d.pid.is_some(),
        match d.pid { Some(p) => p.to_string(), None => "null".to_string() },
        remaining,
        expired,
        pct,
        on_ac,
        cfg.battery_floor,
        fmt_num(cfg.temp_limit),
        cfg.temp_streak,
        fmt_num(cfg.batt_temp_limit),
        json_escape(&cfg.smc_tool.display().to_string()),
        readable,
        soc,
        btemp,
        fan,
        d.stale_warning,
        json_escape(&cfg.log_file().display().to_string()),
        json_escape(&cfg.state_dir.display().to_string()),
        cfg.default_minutes,
        cfg.check_interval,
        now(),
    );
}

fn cmd_on(prog: &str, cfg: &Config, args: &[String]) -> i32 {
    let mins_arg = args.first().cloned().unwrap_or_else(|| cfg.default_minutes.to_string());
    if mins_arg.is_empty() || !mins_arg.chars().all(|c| c.is_ascii_digit()) {
        eprintln!("错误：分钟数必须是正整数");
        return 2;
    }
    // parse handles leading zeros ("08" -> 8) the same way as the former decimal fix.
    let mins: i64 = match mins_arg.parse() { Ok(v) => v, Err(_) => { eprintln!("错误：分钟数必须是正整数"); return 2; } };
    if mins <= 0 {
        eprintln!("错误：分钟数必须大于 0");
        return 2;
    }

    if sys::watchdog_alive(cfg).is_some() {
        println!("已有会话在运行，先执行 '{} off'", prog);
        let d = collect_status(cfg);
        print_status_text(prog, cfg, &d);
        return 1;
    }

    cfg.ensure_state_dir();
    let deadline = now() + mins * 60;
    let _ = fs::write(cfg.session_file(), format!("{} {}\n", deadline, cfg.battery_floor));

    if !sys::sudo_pmset(cfg, &["-a", "disablesleep", "1"]) {
        let _ = fs::remove_file(cfg.session_file());
        eprintln!("启用失败：需要 sudo 权限");
        return 1;
    }

    // The watchdog runs as root. Every setting is passed on the command line
    // because sudo resets HOME and custom environment variables.
    let exe = env::current_exe().unwrap_or_else(|_| PathBuf::from(prog));
    let log = cfg.log_file();
    let log_out = OpenOptions::new().create(true).append(true).open(&log).ok();
    let log_err = OpenOptions::new().create(true).append(true).open(&log).ok();
    let mut cmd = Command::new("sudo");
    cmd.arg(&exe)
        .args([
            "__watchdog",
            &cfg.state_dir.display().to_string(),
            &cfg.check_interval.to_string(),
            &cfg.battery_floor.to_string(),
            &fmt_num(cfg.temp_limit),
            &cfg.temp_streak.to_string(),
            &fmt_num(cfg.batt_temp_limit),
            &cfg.smc_tool.display().to_string(),
        ])
        .stdin(Stdio::null());
    if let Some(f) = log_out { cmd.stdout(Stdio::from(f)); }
    if let Some(f) = log_err { cmd.stderr(Stdio::from(f)); }
    let spawn_ok = cmd.spawn().is_ok();

    let mut alive = false;
    if spawn_ok {
        for _ in 0..30 {
            if sys::watchdog_alive(cfg).is_some() { alive = true; break; }
            sys::sleep_ms(200);
        }
    }
    if !alive {
        let _ = sys::sudo_pmset(cfg, &["-a", "disablesleep", "0"]);
        let _ = fs::remove_file(cfg.session_file());
        eprintln!("看门狗启动失败，已回滚休眠设置，请查看日志：{}", log.display());
        return 1;
    }

    println!("已启用：合盖保持唤醒，{} 分钟后自动恢复休眠。", mins);
    println!("电池供电时若电量低于 {}% 也会自动恢复。", cfg.battery_floor);
    println!("SoC 温度连续 {} 次 ≥ {}°C 时立即恢复休眠。", cfg.temp_streak, fmt_num(cfg.temp_limit));
    println!("手动结束：sudo {} off（或直接 {} off）", exe.display(), prog);
    0
}

fn cmd_off(cfg: &Config) -> i32 {
    if let Some(pid) = sys::watchdog_alive(cfg) {
        let pid_s = pid.to_string();
        let sent = Command::new("sudo").args(["kill", "-TERM", &pid_s]).status().map(|s| s.success()).unwrap_or(false)
            || Command::new("kill").args(["-TERM", &pid_s]).status().map(|s| s.success()).unwrap_or(false);
        let _ = sent;
        for _ in 0..20 {
            if sys::watchdog_alive(cfg).is_none() { break; }
            sys::sleep_ms(200);
        }
    }
    if sys::sudo_pmset(cfg, &["-a", "disablesleep", "0"]) {
        let _ = fs::remove_file(cfg.session_file());
        let _ = fs::remove_file(cfg.pid_file());
        println!("已恢复休眠。");
        0
    } else {
        eprintln!("错误：恢复休眠失败，休眠可能仍处于禁用状态，请手动执行 'sudo pmset -a disablesleep 0'");
        1
    }
}

fn main() {
    let args: Vec<String> = env::args().collect();
    let prog = args.first().map(|s| {
        PathBuf::from(s).file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_else(|| s.clone())
    }).unwrap_or_else(|| "watchdawg".to_string());
    let cfg = Config::from_env();
    let rest: Vec<String> = args.iter().skip(1).cloned().collect();
    let cmd = rest.first().map(|s| s.as_str()).unwrap_or("");

    let code = match cmd {
        "on" => cmd_on(&prog, &cfg, &rest[1..]),
        "off" | "disarm" => cmd_off(&cfg),
        "status" => {
            let d = collect_status(&cfg);
            if rest.iter().skip(1).any(|a| a == "--json") {
                print_status_json(&cfg, &d);
            } else {
                print_status_text(&prog, &cfg, &d);
            }
            0
        }
        "__watchdog" => daemon::run(cfg.clone(), &rest[1..]),
        "help" | "-h" | "--help" => { usage(&prog, &cfg); 0 }
        _ => { usage(&prog, &cfg); if cmd.is_empty() { 0 } else { 2 } }
    };
    // keep rustc happy about the unused Write import when built without tests
    let _ = &mut std::io::sink();
    let _ = writeln!(std::io::sink());
    std::process::exit(code);
}
