//! Thin wrappers around the macOS CLI tools the watchdog relies on:
//! pmset (power state), ps (process lookup) and smcDiagnose (SMC temperature dump).
//! Every function is total: a failing tool yields None / a safe default and never panics.

use crate::config::Config;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::process::Command;
use std::time::Duration;

#[derive(Clone, Debug, PartialEq)]
pub struct BatteryInfo {
    pub percent: i64,
    pub on_ac: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SmcReading {
    /// Hottest SoC sensor (max of TCMz, Tp0E, TCMb, TC10..TC53).
    pub hot: f64,
    /// Hottest battery sensor (max of TB0T, TG0B), 0 when absent.
    pub btemp: f64,
    /// Sum of F0Ac..FnAc (always 0 on Apple Silicon; recorded only).
    pub fan: f64,
}

/// Current value of pmset's SleepDisabled flag ("0"/"1"), read from `pmset -g`.
pub fn disablesleep_value(cfg: &Config) -> String {
    if let Ok(out) = Command::new(&cfg.pmset_tool).arg("-g").output() {
        let text = String::from_utf8_lossy(&out.stdout);
        for line in text.lines() {
            if line.contains("SleepDisabled") {
                if let Some(tok) = line.split_whitespace().nth(1) {
                    return tok.to_string();
                }
            }
        }
    }
    "0".to_string()
}

/// Parse `pmset -g batt`: "Now drawing from 'AC Power'" + "... 95%; ..." lines.
pub fn parse_battery(text: &str) -> Option<BatteryInfo> {
    let mut on_ac = true; // unknown source is treated as AC so the battery guard never misfires
    let mut seen_source = false;
    for line in text.lines() {
        if line.contains("Now drawing from") {
            on_ac = line.contains("AC Power");
            seen_source = true;
        } else if line.contains("InternalBattery") {
            for tok in line.split_whitespace() {
                let digits: String = tok.chars().take_while(|c| c.is_ascii_digit()).collect();
                if !digits.is_empty() && tok.chars().nth(digits.len()) == Some('%') {
                    if let Ok(percent) = digits.parse::<i64>() {
                        return Some(BatteryInfo { percent, on_ac: seen_source && on_ac });
                    }
                }
            }
        }
    }
    None
}

pub fn battery_info(cfg: &Config) -> Option<BatteryInfo> {
    let out = Command::new(&cfg.pmset_tool).args(["-g", "batt"]).output().ok()?;
    parse_battery(&String::from_utf8_lossy(&out.stdout))
}

fn is_hot_key(k: &str) -> bool {
    if k == "TCMz" || k == "Tp0E" || k == "TCMb" {
        return true;
    }
    let b = k.as_bytes();
    b.len() == 4 && b[0] == b'T' && b[1] == b'C' && b[2].is_ascii_digit() && b[3].is_ascii_digit()
}

fn is_batt_key(k: &str) -> bool {
    k == "TB0T" || k == "TG0B"
}

fn is_fan_key(k: &str) -> bool {
    let b = k.as_bytes();
    b.len() == 4 && b[0] == b'F' && b[1].is_ascii_digit() && &k[2..] == "Ac"
}

/// Parse the CSV dump of smcDiagnose ("KEY , value" per line). Returns None when
/// no live SoC temperature key was found, which callers treat as "SMC unreadable".
pub fn parse_smc(text: &str) -> Option<SmcReading> {
    let mut hot: Option<f64> = None;
    let mut btemp: f64 = 0.0;
    let mut fan: f64 = 0.0;
    for line in text.lines() {
        let mut parts = line.split(',');
        let key = parts.next().unwrap_or("").trim();
        let value = parts.next().unwrap_or("").trim();
        let Ok(v) = value.parse::<f64>() else { continue };
        if is_hot_key(key) {
            hot = Some(match hot { Some(h) if h >= v => h, _ => v });
        } else if is_batt_key(key) {
            if v > btemp { btemp = v; }
        } else if is_fan_key(key) {
            fan += v;
        }
    }
    hot.map(|h| SmcReading { hot: h, btemp, fan })
}

/// Run the SMC tool (default /usr/libexec/smcDiagnose) and read temperatures.
/// Unavailable or unparsable output yields None — callers log "SMC unreadable".
pub fn smc_read(cfg: &Config) -> Option<SmcReading> {
    let meta = fs::metadata(&cfg.smc_tool).ok()?;
    if meta.permissions().mode() & 0o111 == 0 {
        return None;
    }
    let out = Command::new(&cfg.smc_tool).output().ok()?;
    parse_smc(&String::from_utf8_lossy(&out.stdout))
}

/// PID of the running root watchdog, if the pid file points at a live
/// `... __watchdog ...` process. ps is used because a normal user cannot
/// signal a root process to test liveness.
pub fn watchdog_alive(cfg: &Config) -> Option<i32> {
    let pid: i32 = fs::read_to_string(cfg.pid_file()).ok()?.trim().parse().ok()?;
    let out = Command::new("ps").args(["-p", &pid.to_string(), "-o", "command="]).output().ok()?;
    let cmd = String::from_utf8_lossy(&out.stdout);
    if cmd.contains("__watchdog") { Some(pid) } else { None }
}

/// Run a pmset command through sudo (interactive password prompt allowed).
pub fn sudo_pmset(cfg: &Config, args: &[&str]) -> bool {
    Command::new("sudo")
        .arg(&cfg.pmset_tool)
        .args(args)
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

/// Run pmset directly (used inside the root watchdog and for best-effort resets).
pub fn pmset_direct(cfg: &Config, args: &[&str]) -> bool {
    Command::new(&cfg.pmset_tool)
        .args(args)
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

pub fn sleep_ms(ms: u64) {
    std::thread::sleep(Duration::from_millis(ms));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn battery_ac_and_percent() {
        let text = "Now drawing from 'AC Power'\n -InternalBattery-0 (id=24838243)\t95%; AC attached; not charging present: true\n";
        assert_eq!(parse_battery(text), Some(BatteryInfo { percent: 95, on_ac: true }));
    }

    #[test]
    fn battery_low_on_battery() {
        let text = "Now drawing from 'Battery Power'\n -InternalBattery-0 (id=1)\t18%; discharging present: true\n";
        assert_eq!(parse_battery(text), Some(BatteryInfo { percent: 18, on_ac: false }));
    }

    #[test]
    fn battery_parse_missing_is_none() {
        assert_eq!(parse_battery("garbage"), None);
    }

    #[test]
    fn smc_picks_hottest_soc_and_battery() {
        let text = "## smcDiagnose 5.00 200\nTIME_DIFF ,0.000000\n#KEY , 2251.000000\nTCMz , 61.5\nTp0E , 64.0\nTCMb , 55.0\nTC10 , 63.25\nTC53 , 59.0\nTB0T , 33.5\nTG0B , 34.0\nF0Ac , 0\nF1Ac , 0\n";
        let r = parse_smc(text).unwrap();
        assert_eq!(r.hot, 64.0);
        assert_eq!(r.btemp, 34.0);
        assert_eq!(r.fan, 0.0);
    }

    #[test]
    fn smc_without_soc_key_is_unreadable() {
        assert!(parse_smc("TB0T , 30.0\nF0Ac , 1200\n").is_none());
    }

    #[test]
    fn fan_keys_sum() {
        let r = parse_smc("TCMz , 50\nF0Ac , 1000\nF1Ac , 500\n").unwrap();
        assert_eq!(r.fan, 1500.0);
    }
}
