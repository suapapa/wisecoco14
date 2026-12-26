use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use chrono::{DateTime, Local, Utc};
use serde_json::Value;

use crate::config::UsageCommandConfig;

#[derive(Debug, Clone)]
pub struct QuotaBucket {
    pub remaining_pct: u8,
    pub reset_label: String,
}

#[derive(Debug, Clone)]
pub struct UsageGroup {
    pub name: String,
    pub five_hour: Option<QuotaBucket>,
    pub weekly: Option<QuotaBucket>,
}

#[derive(Debug, Clone)]
pub struct AntigravityUsage {
    pub groups: Vec<UsageGroup>,
    pub source_label: String,
    pub error: Option<String>,
    pub stale: bool,
}

impl Default for AntigravityUsage {
    fn default() -> Self {
        Self {
            groups: Vec::new(),
            source_label: "agy usage --json".to_string(),
            error: Some("불러오는 중...".to_string()),
            stale: false,
        }
    }
}

#[derive(Debug, Clone)]
pub struct GrokUsage {
    pub plan: String,
    pub period: String,
    pub used_percent: f64,
    pub left_percent: f64,
    pub resets_at_local: String,
    pub resets_countdown: String,
    pub pay_as_you_go_on: bool,
    pub source_label: String,
    pub error: Option<String>,
    pub stale: bool,
}

impl Default for GrokUsage {
    fn default() -> Self {
        Self {
            plan: "-".to_string(),
            period: "Monthly".to_string(),
            used_percent: 0.0,
            left_percent: 100.0,
            resets_at_local: "-".to_string(),
            resets_countdown: "-".to_string(),
            pay_as_you_go_on: false,
            source_label: "grok usage --json".to_string(),
            error: Some("불러오는 중...".to_string()),
            stale: false,
        }
    }
}

fn short_group_name(raw: &str) -> String {
    let lower = raw.to_ascii_lowercase();
    if lower.contains("claude") && lower.contains("gpt") {
        "CLAUDE / GPT".to_string()
    } else {
        raw.trim().to_ascii_uppercase()
    }
}

pub fn format_reset_countdown(reset_utc: &str, remaining_pct: u8, now: DateTime<Utc>) -> String {
    let trimmed = reset_utc.trim();
    if trimmed.is_empty() {
        return if remaining_pct >= 100 {
            "full".to_string()
        } else {
            "-".to_string()
        };
    }
    let Ok(dt) = DateTime::parse_from_rfc3339(trimmed) else {
        return trimmed.to_string();
    };
    let delta = dt.with_timezone(&Utc).signed_duration_since(now);
    let secs = delta.num_seconds();
    if secs <= 0 {
        return "soon".to_string();
    }
    let days = secs / 86_400;
    let hours = (secs % 86_400) / 3_600;
    let mins = (secs % 3_600) / 60;
    if days > 0 {
        format!("rst {days}d {hours:02}h")
    } else {
        format!("rst {hours:02}:{mins:02}")
    }
}

pub fn parse_agy_json(raw: &str, now: DateTime<Utc>) -> Result<AntigravityUsage> {
    let v: Value = serde_json::from_str(raw).context("invalid agy usage JSON")?;
    let groups_val = v
        .pointer("/command/data/groups")
        .and_then(Value::as_array)
        .context("missing command.data.groups in agy usage JSON")?;

    let mut groups = Vec::new();
    for g in groups_val {
        let name = g
            .get("name")
            .and_then(Value::as_str)
            .map(short_group_name)
            .unwrap_or_else(|| "UNKNOWN".to_string());
        let mut five_hour = None;
        let mut weekly = None;
        if let Some(buckets) = g.get("buckets").and_then(Value::as_array) {
            for b in buckets {
                let frac = b
                    .get("remaining_fraction")
                    .and_then(Value::as_f64)
                    .unwrap_or(0.0)
                    .clamp(0.0, 1.0);
                let pct = (frac * 100.0).round().clamp(0.0, 100.0) as u8;
                let reset_raw = b.get("reset_time").and_then(Value::as_str).unwrap_or("");
                let bucket = QuotaBucket {
                    remaining_pct: pct,
                    reset_label: format_reset_countdown(reset_raw, pct, now),
                };
                let win = b
                    .get("window")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_ascii_lowercase();
                if win.contains("5h") || win.contains("five") {
                    five_hour = Some(bucket);
                } else if win.contains("week") {
                    weekly = Some(bucket);
                }
            }
        }
        groups.push(UsageGroup {
            name,
            five_hour,
            weekly,
        });
    }

    Ok(AntigravityUsage {
        groups,
        source_label: "agy usage --json".to_string(),
        error: None,
        stale: false,
    })
}

pub fn parse_agy_tsv(raw: &str, now: DateTime<Utc>) -> Result<AntigravityUsage> {
    let mut groups: Vec<UsageGroup> = Vec::new();
    for line in raw.lines() {
        let line = line.trim_end_matches('\r');
        if line.trim().is_empty() {
            continue;
        }
        let cols: Vec<&str> = line.split('\t').collect();
        if cols.len() < 3 {
            continue;
        }
        let name = short_group_name(cols[0]);
        let label = cols[1].to_ascii_lowercase();
        let pct_str = cols[2].trim().trim_end_matches('%');
        let Ok(pct_f) = pct_str.parse::<f64>() else {
            continue;
        };
        let pct = pct_f.round().clamp(0.0, 100.0) as u8;
        let reset_raw = cols.get(3).copied().unwrap_or("");
        let bucket = QuotaBucket {
            remaining_pct: pct,
            reset_label: format_reset_countdown(reset_raw, pct, now),
        };
        let idx = if let Some(i) = groups.iter().position(|g| g.name == name) {
            i
        } else {
            groups.push(UsageGroup {
                name,
                five_hour: None,
                weekly: None,
            });
            groups.len() - 1
        };
        if label.contains("five") || label.contains("5h") {
            groups[idx].five_hour = Some(bucket);
        } else if label.contains("week") {
            groups[idx].weekly = Some(bucket);
        }
    }
    if groups.is_empty() {
        anyhow::bail!("no usage rows parsed from agy TSV output");
    }
    Ok(AntigravityUsage {
        groups,
        source_label: "agy usage".to_string(),
        error: None,
        stale: false,
    })
}

fn capitalize_first(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(first) => first.to_ascii_uppercase().to_string() + chars.as_str(),
        None => String::new(),
    }
}

fn format_grok_reset_countdown(reset_utc: &str, now: DateTime<Utc>) -> (String, String) {
    let trimmed = reset_utc.trim();
    let Ok(parsed) = DateTime::parse_from_rfc3339(trimmed) else {
        return (trimmed.to_string(), "-".to_string());
    };
    let local_str = parsed
        .with_timezone(&Local)
        .format("%m/%d %H:%M")
        .to_string();
    let secs = parsed
        .with_timezone(&Utc)
        .signed_duration_since(now)
        .num_seconds();
    let countdown = if secs <= 0 {
        "곧 초기화".to_string()
    } else {
        let days = secs / 86_400;
        let hours = (secs % 86_400) / 3_600;
        let mins = (secs % 3_600) / 60;
        if days > 0 {
            format!("{days}d {hours:02}h 남음")
        } else {
            format!("{hours:02}h {mins:02}m 남음")
        }
    };
    (local_str, countdown)
}

pub fn parse_grok_json(raw: &str, now: DateTime<Utc>) -> Result<GrokUsage> {
    let v: Value = serde_json::from_str(raw).context("invalid grok usage JSON")?;
    let plan = v
        .get("plan")
        .and_then(Value::as_str)
        .unwrap_or("Pro")
        .to_string();
    let period_raw = v
        .get("period")
        .and_then(Value::as_str)
        .unwrap_or("monthly");
    let period = capitalize_first(period_raw);
    let used_percent = v
        .get("usedPercent")
        .and_then(Value::as_f64)
        .context("missing usedPercent in grok usage JSON")?
        .clamp(0.0, 100.0);
    let left_percent = (100.0 - used_percent).clamp(0.0, 100.0);
    let resets_raw = v.get("resetsAt").and_then(Value::as_str).unwrap_or("");
    let (resets_at_local, resets_countdown) = format_grok_reset_countdown(resets_raw, now);
    let payg_mode = v
        .pointer("/payAsYouGo/mode")
        .and_then(Value::as_str)
        .unwrap_or("disabled");
    let pay_as_you_go_on = payg_mode.eq_ignore_ascii_case("enabled")
        || payg_mode.eq_ignore_ascii_case("on")
        || payg_mode.eq_ignore_ascii_case("active");

    Ok(GrokUsage {
        plan,
        period,
        used_percent,
        left_percent,
        resets_at_local,
        resets_countdown,
        pay_as_you_go_on,
        source_label: "grok usage --json".to_string(),
        error: None,
        stale: false,
    })
}

pub fn parse_grok_text(raw: &str) -> Result<GrokUsage> {
    let mut plan = "Pro".to_string();
    let mut period = "Monthly".to_string();
    let mut used_opt = None;
    let mut reset = "-".to_string();

    for line in raw.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("Plan:") {
            plan = rest.trim().to_string();
        } else if let Some(rest) = trimmed.strip_prefix("Monthly limit:") {
            period = "Monthly".to_string();
            let num = rest.trim().trim_end_matches('%');
            if let Ok(v) = num.parse::<f64>() {
                used_opt = Some(v.clamp(0.0, 100.0));
            }
        } else if let Some(rest) = trimmed.strip_prefix("Weekly limit:") {
            period = "Weekly".to_string();
            let num = rest.trim().trim_end_matches('%');
            if let Ok(v) = num.parse::<f64>() {
                used_opt = Some(v.clamp(0.0, 100.0));
            }
        } else if let Some(rest) = trimmed.strip_prefix("Next reset:") {
            reset = rest.trim().to_string();
        }
    }

    let used_percent = used_opt.context("missing limit percentage in grok usage text")?;
    Ok(GrokUsage {
        plan,
        period,
        used_percent,
        left_percent: (100.0 - used_percent).clamp(0.0, 100.0),
        resets_at_local: reset,
        resets_countdown: String::new(),
        pay_as_you_go_on: false,
        source_label: "grok usage".to_string(),
        error: None,
        stale: false,
    })
}

fn resolve_command_binary(bin: &str) -> String {
    let p = PathBuf::from(bin);
    if p.is_file() {
        return bin.to_string();
    }
    if !bin.contains('/') {
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_default();
        for cand in [
            home.join(".local/bin").join(bin),
            PathBuf::from("/Applications/cmux.app/Contents/Resources/bin").join(bin),
            PathBuf::from("/opt/homebrew/bin").join(bin),
            PathBuf::from("/usr/local/bin").join(bin),
        ] {
            if cand.is_file() {
                return cand.to_string_lossy().into_owned();
            }
        }
    } else if let Some(name) = p.file_name().and_then(|s| s.to_str()) {
        // If configured absolute path doesn't exist on this machine, fall back to basename on PATH.
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_default();
        for cand in [
            home.join(".local/bin").join(name),
            PathBuf::from("/Applications/cmux.app/Contents/Resources/bin").join(name),
            PathBuf::from("/opt/homebrew/bin").join(name),
        ] {
            if cand.is_file() {
                return cand.to_string_lossy().into_owned();
            }
        }
        return name.to_string();
    }
    bin.to_string()
}

fn run_command_with_timeout(argv: &[String], timeout_sec: u64) -> Result<String> {
    let Some((first, args)) = argv.split_first() else {
        anyhow::bail!("empty command");
    };
    let bin = resolve_command_binary(first);
    let mut child = Command::new(&bin)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .with_context(|| format!("failed to spawn `{bin}`"))?;

    let deadline = Instant::now() + Duration::from_secs(timeout_sec.max(1));
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    anyhow::bail!("command `{bin}` timed out after {timeout_sec}s");
                }
                thread::sleep(Duration::from_millis(25));
            }
            Err(e) => return Err(e).context("wait failed"),
        }
    }

    let out = child.wait_with_output().context("failed to read output")?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        anyhow::bail!("`{bin}` exited {}: {}", out.status, stderr.trim());
    }
    String::from_utf8(out.stdout).context("non-UTF8 command output")
}

pub fn fetch_antigravity(cfg: &UsageCommandConfig, timeout_sec: u64) -> Result<AntigravityUsage> {
    if !cfg.enabled {
        return Ok(AntigravityUsage {
            groups: Vec::new(),
            source_label: "disabled".to_string(),
            error: Some("비활성화됨".to_string()),
            stale: false,
        });
    }
    let now = Utc::now();
    if let Ok(raw) = run_command_with_timeout(&cfg.command, timeout_sec)
        && let Ok(parsed) = parse_agy_json(&raw, now)
    {
        return Ok(parsed);
    }
    if !cfg.fallback_command.is_empty() {
        let raw = run_command_with_timeout(&cfg.fallback_command, timeout_sec)?;
        return parse_agy_tsv(&raw, now);
    }
    let raw = run_command_with_timeout(&cfg.command, timeout_sec)?;
    parse_agy_json(&raw, now)
}

pub fn fetch_grokbuild(cfg: &UsageCommandConfig, timeout_sec: u64) -> Result<GrokUsage> {
    if !cfg.enabled {
        return Ok(GrokUsage {
            source_label: "disabled".to_string(),
            error: Some("비활성화됨".to_string()),
            ..GrokUsage::default()
        });
    }
    let now = Utc::now();
    if let Ok(raw) = run_command_with_timeout(&cfg.command, timeout_sec)
        && let Ok(parsed) = parse_grok_json(&raw, now)
    {
        return Ok(parsed);
    }
    if !cfg.fallback_command.is_empty() {
        let raw = run_command_with_timeout(&cfg.fallback_command, timeout_sec)?;
        return parse_grok_text(&raw);
    }
    let raw = run_command_with_timeout(&cfg.command, timeout_sec)?;
    parse_grok_json(&raw, now)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn parses_real_agy_usage_json() {
        let raw = r#"{
          "status": "SUCCESS",
          "command": {
            "name": "usage",
            "data": {
              "groups": [
                {
                  "name": "Gemini Models",
                  "buckets": [
                    {"id":"gemini-weekly","window":"weekly","remaining_fraction":0.84258,"reset_time":"2026-12-28T10:56:04Z"},
                    {"id":"gemini-5h","window":"5h","remaining_fraction":0.74984,"reset_time":"2026-12-26T09:25:02Z"}
                  ]
                },
                {
                  "name": "Claude and GPT models",
                  "buckets": [
                    {"id":"3p-weekly","window":"weekly","remaining_fraction":1,"reset_time":""},
                    {"id":"3p-5h","window":"5h","remaining_fraction":1}
                  ]
                }
              ]
            }
          }
        }"#;
        let now = Utc.with_ymd_and_hms(2026, 12, 26, 8, 11, 0).unwrap();
        let u = parse_agy_json(raw, now).unwrap();
        assert_eq!(u.groups.len(), 2);
        assert_eq!(u.groups[0].name, "GEMINI MODELS");
        assert_eq!(u.groups[0].five_hour.as_ref().unwrap().remaining_pct, 75);
        assert_eq!(
            u.groups[0].five_hour.as_ref().unwrap().reset_label,
            "rst 01:14"
        );
        assert_eq!(u.groups[0].weekly.as_ref().unwrap().remaining_pct, 84);
        assert_eq!(
            u.groups[0].weekly.as_ref().unwrap().reset_label,
            "rst 2d 02h"
        );
        assert_eq!(u.groups[1].name, "CLAUDE / GPT");
        assert_eq!(u.groups[1].five_hour.as_ref().unwrap().reset_label, "full");
    }

    #[test]
    fn parses_real_agy_usage_tsv_fallback() {
        let raw = "Gemini Models\tWeekly Limit Remaining\t84%\t2026-12-28T10:56:04Z\n\
                   Gemini Models\tFive Hour Limit Remaining\t75%\t2026-12-26T09:25:02Z\n\
                   Claude and GPT models\tWeekly Limit Remaining\t100%\t\n\
                   Claude and GPT models\tFive Hour Limit Remaining\t100%\t\n";
        let now = Utc.with_ymd_and_hms(2026, 12, 26, 8, 11, 0).unwrap();
        let u = parse_agy_tsv(raw, now).unwrap();
        assert_eq!(u.source_label, "agy usage");
        assert_eq!(u.groups[0].five_hour.as_ref().unwrap().remaining_pct, 75);
        assert_eq!(u.groups[1].weekly.as_ref().unwrap().reset_label, "full");
    }

    #[test]
    fn parses_real_grok_usage_json_and_clamps() {
        let raw = r#"{
          "status": "ok",
          "plan": "Pro",
          "period": "monthly",
          "usedPercent": 51.095726,
          "resetsAt": "2027-01-01T15:03:59Z",
          "payAsYouGo": {"mode": "disabled"}
        }"#;
        let now = Utc.with_ymd_and_hms(2026, 12, 26, 8, 0, 0).unwrap();
        let u = parse_grok_json(raw, now).unwrap();
        assert_eq!(u.plan, "Pro");
        assert_eq!(u.period, "Monthly");
        assert!((u.used_percent - 51.095726).abs() < 0.001);
        assert!((u.left_percent - 48.904274).abs() < 0.001);
        assert!(!u.pay_as_you_go_on);
        assert_eq!(u.resets_countdown, "6d 07h 남음");
    }

    #[test]
    fn parses_grok_usage_text_fallback() {
        let raw = "Plan: Pro\nMonthly limit: 51%\nNext reset: January 2, 00:03\n";
        let u = parse_grok_text(raw).unwrap();
        assert_eq!(u.plan, "Pro");
        assert!((u.used_percent - 51.0).abs() < 0.01);
        assert!((u.left_percent - 49.0).abs() < 0.01);
        assert_eq!(u.resets_at_local, "January 2, 00:03");
    }

    #[test]
    fn malformed_outputs_return_err() {
        assert!(parse_agy_json("not-json", Utc::now()).is_err());
        assert!(parse_grok_json("{\"plan\":\"Pro\"}", Utc::now()).is_err());
        assert!(parse_grok_text("nothing useful").is_err());
    }
}
