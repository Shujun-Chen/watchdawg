//! The watchdog itself: a root loop that restores sleep when the session is over,
//! the battery runs low on battery power, or the SoC overheats.
//!
//! The safety decisions are pure functions (judge_*), so they can be unit tested
//! without touching pmset or sudo. The loop only wires them to the system.

use crate::config::{fmt_num, log_line, now, Config};
use crate::sys::{self, BatteryInfo, SmcReading};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

static STOP: AtomicBool = AtomicBool::new(false);

#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Verdict {
    Ok,
    Timeout,
    LowBattery,
    OverheatSoc,
    OverheatBattery,
}

/// Session deadline reached?
pub fn judge_timeout(now_ts: i64, deadline: i64, floor: Option<i64>) -> Verdict {
    let _ = floor;
    if now_ts >= deadline { Verdict::Timeout } else { Verdict::Ok }
}

/// On battery power only: below the floor? Plugged in never disarms on percentage.
pub fn judge_battery(info: Option<&BatteryInfo>, floor: i64) -> Verdict {
    match info {
        Some(b) if !b.on_ac && b.percent < floor => Verdict::LowBattery,
        _ => Verdict::Ok,
    }
}

/// One thermal step: returns the new consecutive-over-threshold streak and a verdict.
pub fn judge_thermal(cfg: &Config, reading: Option<&SmcReading>, streak: i64) -> (i64, Verdict) {
    let Some(r) = reading else {
        // SMC unreadable: never trip, but reset the streak (matches the old script).
        return (0, Verdict::Ok);
    };
    if r.hot >= cfg.temp_limit {
        let s = streak + 1;
        if s >= cfg.temp_streak { (s, Verdict::OverheatSoc) } else { (s, Verdict::Ok) }
    } else if r.btemp >= cfg.batt_temp_limit {
        let s = streak + 1;
        if s >= cfg.temp_streak { (s, Verdict::OverheatBattery) } else { (s, Verdict::Ok) }
    } else {
        (0, Verdict::Ok)
    }
}

fn disarm(cfg: &Config) {
    let _ = sys::pmset_direct(cfg, &["-a", "disablesleep", "0"]);
    let _ = fs::remove_file(cfg.session_file());
    let _ = fs::remove_file(cfg.pid_file());
    log_line(&cfg.log_file(), "auto-disarmed");
}

extern "C" fn on_signal(_sig: i32) {
    STOP.store(true, Ordering::SeqCst);
}

extern "C" {
    fn signal(sig: i32, handler: usize) -> usize;
}

fn sleep_interruptible(total_secs: i64) -> bool {
    let mut elapsed_ms: i64 = 0;
    let total_ms = total_secs.max(1) * 1000;
    while elapsed_ms < total_ms {
        if STOP.load(Ordering::SeqCst) {
            return false;
        }
        let step = std::cmp::min(100, total_ms - elapsed_ms);
        sys::sleep_ms(step as u64);
        elapsed_ms += step;
    }
    !STOP.load(Ordering::SeqCst)
}

fn apply_args(cfg: &mut Config, args: &[String]) {
    if let Some(v) = args.first() { if !v.is_empty() { cfg.state_dir = PathBuf::from(v); } }
    if let Some(v) = args.get(1).and_then(|s| s.parse::<i64>().ok()) { cfg.check_interval = v.max(1); }
    if let Some(v) = args.get(2).and_then(|s| s.parse::<i64>().ok()) { cfg.battery_floor = v; }
    if let Some(v) = args.get(3).and_then(|s| s.parse::<f64>().ok()) { cfg.temp_limit = v; }
    if let Some(v) = args.get(4).and_then(|s| s.parse::<i64>().ok()) { cfg.temp_streak = v.max(1); }
    if let Some(v) = args.get(5).and_then(|s| s.parse::<f64>().ok()) { cfg.batt_temp_limit = v; }
    if let Some(v) = args.get(6) { if !v.is_empty() { cfg.smc_tool = PathBuf::from(v); } }
}

/// Entry point of `watchdawg __watchdog <state_dir> <interval> <floor> <temp_limit>
/// <temp_streak> <batt_temp_limit> <smc_tool>`. Values come as arguments because
/// sudo resets HOME and custom environment variables.
pub fn run(mut cfg: Config, args: &[String]) -> i32 {
    apply_args(&mut cfg, args);
    cfg.ensure_state_dir();
    let log = cfg.log_file();
    let pid = std::process::id();
    let _ = fs::write(cfg.pid_file(), format!("{}\n", pid));
    log_line(&log, &format!("watchdog started pid={}", pid));

    unsafe {
        signal(15, on_signal as *const () as usize); // SIGTERM
        signal(2, on_signal as *const () as usize);  // SIGINT
    }

    let mut streak: i64 = 0;
    loop {
        if !sleep_interruptible(cfg.check_interval) {
            disarm(&cfg);
            return 0;
        }
        if !cfg.session_file().exists() {
            disarm(&cfg);
            return 0;
        }
        let content = fs::read_to_string(cfg.session_file()).unwrap_or_default();
        let mut parts = content.split_whitespace();
        let deadline: Option<i64> = parts.next().and_then(|s| s.parse().ok());
        let floor: i64 = parts.next().and_then(|s| s.parse().ok()).unwrap_or(cfg.battery_floor);
        let Some(deadline) = deadline else {
            disarm(&cfg);
            return 0;
        };

        if judge_timeout(now(), deadline, Some(floor)) == Verdict::Timeout {
            log_line(&log, "session timeout, disarming");
            disarm(&cfg);
            return 0;
        }

        let battery = sys::battery_info(&cfg);
        if judge_battery(battery.as_ref(), floor) == Verdict::LowBattery {
            let pct = battery.as_ref().map(|b| b.percent).unwrap_or(-1);
            log_line(&log, &format!("battery {}% below floor {}, disarming", pct, floor));
            disarm(&cfg);
            return 0;
        }

        let reading = sys::smc_read(&cfg);
        let next = judge_thermal(&cfg, reading.as_ref(), streak);
        match (&reading, next.1) {
            (None, _) => {
                log_line(&log, &format!("thermal: SMC unreadable (tool={}), skipping check", cfg.smc_tool.display()));
            }
            (Some(r), verdict) => {
                log_line(&log, &format!(
                    "thermal: soc={:.1}C batt={:.1}C fan={:.0}rpm limit={}C",
                    r.hot, r.btemp, r.fan, fmt_num(cfg.temp_limit)
                ));
                if r.hot >= cfg.temp_limit {
                    log_line(&log, &format!(
                        "thermal: soc {:.1}C >= {}C (streak {}/{})",
                        r.hot, fmt_num(cfg.temp_limit), next.0, cfg.temp_streak
                    ));
                } else if r.btemp >= cfg.batt_temp_limit {
                    log_line(&log, &format!(
                        "thermal: batt {:.1}C >= {}C (streak {}/{})",
                        r.btemp, fmt_num(cfg.batt_temp_limit), next.0, cfg.temp_streak
                    ));
                }
                match verdict {
                    Verdict::OverheatSoc => {
                        log_line(&log, &format!("overheat: soc {:.1}C sustained {} checks, disarming", r.hot, next.0));
                        disarm(&cfg);
                        return 0;
                    }
                    Verdict::OverheatBattery => {
                        log_line(&log, &format!("overheat: battery {:.1}C sustained, disarming", r.btemp));
                        disarm(&cfg);
                        return 0;
                    }
                    _ => {}
                }
            }
        }
        streak = next.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;

    fn cfg() -> Config {
        let mut c = Config::from_env();
        c.temp_limit = 95.0;
        c.temp_streak = 3;
        c.batt_temp_limit = 45.0;
        c
    }

    fn reading(hot: f64, btemp: f64) -> SmcReading {
        SmcReading { hot, btemp, fan: 0.0 }
    }

    #[test]
    fn timeout_at_or_after_deadline() {
        assert_eq!(judge_timeout(100, 101, None), Verdict::Ok);
        assert_eq!(judge_timeout(101, 101, None), Verdict::Timeout);
        assert_eq!(judge_timeout(200, 101, None), Verdict::Timeout);
    }

    #[test]
    fn battery_guard_only_on_battery_power() {
        let low_batt = BatteryInfo { percent: 10, on_ac: false };
        let low_ac = BatteryInfo { percent: 10, on_ac: true };
        assert_eq!(judge_battery(Some(&low_batt), 20), Verdict::LowBattery);
        assert_eq!(judge_battery(Some(&low_ac), 20), Verdict::Ok);
        assert_eq!(judge_battery(Some(&BatteryInfo { percent: 20, on_ac: false }), 20), Verdict::Ok);
        assert_eq!(judge_battery(None, 20), Verdict::Ok);
    }

    #[test]
    fn soc_overheat_needs_streak() {
        let c = cfg();
        let hot = reading(96.0, 30.0);
        let (s, v) = judge_thermal(&c, Some(&hot), 0);
        assert_eq!((s, v), (1, Verdict::Ok));
        let (s, v) = judge_thermal(&c, Some(&hot), 1);
        assert_eq!((s, v), (2, Verdict::Ok));
        let (s, v) = judge_thermal(&c, Some(&hot), 2);
        assert_eq!((s, v), (3, Verdict::OverheatSoc));
    }

    #[test]
    fn below_threshold_resets_streak() {
        let c = cfg();
        let (s, v) = judge_thermal(&c, Some(&reading(94.9, 30.0)), 2);
        assert_eq!((s, v), (0, Verdict::Ok));
    }

    #[test]
    fn battery_temperature_is_secondary_trigger() {
        let c = cfg();
        let (s, v) = judge_thermal(&c, Some(&reading(60.0, 46.0)), 2);
        assert_eq!((s, v), (3, Verdict::OverheatBattery));
    }

    #[test]
    fn unreadable_smc_never_disarms_and_resets_streak() {
        let c = cfg();
        let (s, v) = judge_thermal(&c, None, 2);
        assert_eq!((s, v), (0, Verdict::Ok));
    }
}
