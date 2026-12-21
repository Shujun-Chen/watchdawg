use std::env;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Runtime configuration, assembled from optional WATCHDOG_* environment variables.
#[derive(Clone, Debug)]
pub struct Config {
    pub state_dir: PathBuf,
    pub battery_floor: i64,
    pub default_minutes: i64,
    pub check_interval: i64,
    pub temp_limit: f64,
    pub temp_streak: i64,
    pub batt_temp_limit: f64,
    pub smc_tool: PathBuf,
    /// pmset lives in /usr/sbin; the override exists so tests can mock it.
    pub pmset_tool: String,
}

pub const DEFAULT_BATTERY_FLOOR: i64 = 20;
pub const DEFAULT_MINUTES: i64 = 120;
pub const DEFAULT_CHECK_INTERVAL: i64 = 60;
pub const DEFAULT_TEMP_LIMIT: f64 = 95.0;
pub const DEFAULT_TEMP_STREAK: i64 = 3;
pub const DEFAULT_BATT_TEMP_LIMIT: f64 = 45.0;
pub const DEFAULT_SMC_TOOL: &str = "/usr/libexec/smcDiagnose";

fn env_i64(name: &str, default: i64) -> i64 {
    env::var(name).ok().and_then(|v| v.trim().parse::<i64>().ok()).unwrap_or(default)
}

fn env_f64(name: &str, default: f64) -> f64 {
    env::var(name).ok().and_then(|v| v.trim().parse::<f64>().ok()).unwrap_or(default)
}

fn env_str(name: &str, default: &str) -> String {
    match env::var(name) {
        Ok(v) if !v.trim().is_empty() => v.trim().to_string(),
        _ => default.to_string(),
    }
}

impl Config {
    pub fn from_env() -> Config {
        let home = env::var("HOME").unwrap_or_else(|_| ".".to_string());
        let state_dir = env::var("WATCHDOG_STATE_DIR")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(&home).join(".看门狗"));
        Config {
            state_dir,
            battery_floor: env_i64("WATCHDOG_BATTERY_FLOOR", DEFAULT_BATTERY_FLOOR),
            default_minutes: env_i64("WATCHDOG_DEFAULT_MINUTES", DEFAULT_MINUTES),
            check_interval: env_i64("WATCHDOG_CHECK_INTERVAL", DEFAULT_CHECK_INTERVAL).max(1),
            temp_limit: env_f64("WATCHDOG_TEMP_LIMIT", DEFAULT_TEMP_LIMIT),
            temp_streak: env_i64("WATCHDOG_TEMP_STREAK", DEFAULT_TEMP_STREAK).max(1),
            batt_temp_limit: env_f64("WATCHDOG_BATT_TEMP_LIMIT", DEFAULT_BATT_TEMP_LIMIT),
            smc_tool: PathBuf::from(env_str("WATCHDOG_SMC_TOOL", DEFAULT_SMC_TOOL)),
            pmset_tool: env_str("WATCHDOG_PMSET_TOOL", "pmset"),
        }
    }

    pub fn session_file(&self) -> PathBuf { self.state_dir.join("session") }
    pub fn pid_file(&self) -> PathBuf { self.state_dir.join("watchdog.pid") }
    pub fn log_file(&self) -> PathBuf { self.state_dir.join("watchdog.log") }

    pub fn ensure_state_dir(&self) {
        let _ = fs::create_dir_all(&self.state_dir);
    }
}

pub fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// Format a number the way the helper text does: 95 stays "95", 95.5 stays "95.5".
pub fn fmt_num(v: f64) -> String {
    if (v.fract()).abs() < f64::EPSILON { format!("{}", v as i64) } else {
        let s = format!("{:.2}", v);
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

#[repr(C)]
struct Tm {
    tm_sec: i32,
    tm_min: i32,
    tm_hour: i32,
    tm_mday: i32,
    tm_mon: i32,
    tm_year: i32,
    tm_wday: i32,
    tm_yday: i32,
    tm_isdst: i32,
    tm_gmtoff: i64,
    tm_zone: *const u8,
}

extern "C" {
    fn localtime_r(timep: *const i64, result: *mut Tm) -> *mut Tm;
}

/// Local wall-clock timestamp "YYYY-MM-DD HH:MM:SS".
pub fn timestamp() -> String {
    let t = now();
    let mut tm = Tm {
        tm_sec: 0, tm_min: 0, tm_hour: 0, tm_mday: 1, tm_mon: 0, tm_year: 70,
        tm_wday: 0, tm_yday: 0, tm_isdst: 0, tm_gmtoff: 0, tm_zone: std::ptr::null(),
    };
    let ok = unsafe { !localtime_r(&t, &mut tm).is_null() };
    if !ok {
        return format!("{}", t);
    }
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
        tm.tm_year + 1900, tm.tm_mon + 1, tm.tm_mday, tm.tm_hour, tm.tm_min, tm.tm_sec
    )
}

/// Append one line to the watchdog log. Failures are ignored on purpose: logging
/// must never take the watchdog down.
pub fn log_line(log: &Path, msg: &str) {
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(log) {
        let _ = writeln!(f, "{} {}", timestamp(), msg);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fmt_num_trims() {
        assert_eq!(fmt_num(95.0), "95");
        assert_eq!(fmt_num(95.5), "95.5");
        assert_eq!(fmt_num(20.25), "20.25");
    }
}
