use std::process::Command;

use anyhow::{Context, Result};
use chrono::{DateTime, Local, Timelike};
use serde_json::Value;

use crate::config::WeatherConfig;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WeatherIcon {
    Clear,
    PartlyCloudy,
    Cloudy,
    Fog,
    Rain,
    Snow,
    Storm,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AirLevel {
    Good,
    Moderate,
    Bad,
    VeryBad,
    Unknown,
}

#[derive(Debug, Clone)]
pub struct WeatherSnapshot {
    pub display_name: String,
    pub temp_c: f32,
    pub apparent_c: f32,
    pub humidity_pct: u8,
    pub icon: WeatherIcon,
    pub condition_ko: String,
    pub today_max_c: f32,
    pub today_min_c: f32,
    pub tomorrow_max_c: f32,
    pub tomorrow_min_c: f32,
    pub upcoming: [(String, f32); 2],
    #[allow(dead_code)]
    pub pm10: Option<f32>,
    #[allow(dead_code)]
    pub pm25: Option<f32>,
    pub air_grade_ko: String,
    pub air_level: AirLevel,
    pub loaded: bool,
    pub stale: bool,
}

impl WeatherSnapshot {
    pub fn placeholder(display_name: &str) -> Self {
        Self {
            display_name: display_name.to_string(),
            temp_c: 0.0,
            apparent_c: 0.0,
            humidity_pct: 0,
            icon: WeatherIcon::PartlyCloudy,
            condition_ko: "갱신 중".to_string(),
            today_max_c: 0.0,
            today_min_c: 0.0,
            tomorrow_max_c: 0.0,
            tomorrow_min_c: 0.0,
            upcoming: [("--시".to_string(), 0.0), ("--시".to_string(), 0.0)],
            pm10: None,
            pm25: None,
            air_grade_ko: "미세 -".to_string(),
            air_level: AirLevel::Unknown,
            loaded: false,
            stale: false,
        }
    }
}

pub fn wmo_to_ko_and_icon(code: u16) -> (&'static str, WeatherIcon) {
    match code {
        0 => ("맑음", WeatherIcon::Clear),
        1 | 2 => ("구름 조금", WeatherIcon::PartlyCloudy),
        3 => ("흐림", WeatherIcon::Cloudy),
        45 | 48 => ("안개", WeatherIcon::Fog),
        51 | 53 | 55 | 56 | 57 => ("이슬비", WeatherIcon::Rain),
        61 | 63 | 65 | 66 | 67 | 80 | 81 | 82 => ("비", WeatherIcon::Rain),
        71 | 73 | 75 | 77 | 85 | 86 => ("눈", WeatherIcon::Snow),
        95 | 96 | 99 => ("뇌우", WeatherIcon::Storm),
        _ => ("흐림", WeatherIcon::Cloudy),
    }
}

/// Uses Korea Ministry of Environment PM2.5 / PM10 thresholds (takes the worse grade).
pub fn air_quality_grade(pm10: Option<f32>, pm25: Option<f32>) -> (&'static str, AirLevel) {
    let rank_10 = pm10.map(|v| {
        if v <= 30.0 {
            0
        } else if v <= 80.0 {
            1
        } else if v <= 150.0 {
            2
        } else {
            3
        }
    });
    let rank_25 = pm25.map(|v| {
        if v <= 15.0 {
            0
        } else if v <= 35.0 {
            1
        } else if v <= 75.0 {
            2
        } else {
            3
        }
    });
    let rank = match (rank_10, rank_25) {
        (Some(a), Some(b)) => Some(a.max(b)),
        (Some(a), None) => Some(a),
        (None, Some(b)) => Some(b),
        (None, None) => None,
    };
    match rank {
        Some(0) => ("미세 좋음", AirLevel::Good),
        Some(1) => ("미세 보통", AirLevel::Moderate),
        Some(2) => ("미세 나쁨", AirLevel::Bad),
        Some(3) => ("미세 매우나쁨", AirLevel::VeryBad),
        _ => ("미세 -", AirLevel::Unknown),
    }
}

pub fn parse_forecast_json(
    raw: &str,
    display_name: &str,
    now_local: DateTime<Local>,
) -> Result<WeatherSnapshot> {
    let v: Value = serde_json::from_str(raw).context("invalid Open-Meteo forecast JSON")?;
    let current = v
        .get("current")
        .context("missing `current` in forecast JSON")?;
    let temp_c = current
        .get("temperature_2m")
        .and_then(Value::as_f64)
        .context("missing current.temperature_2m")? as f32;
    let apparent_c = current
        .get("apparent_temperature")
        .and_then(Value::as_f64)
        .unwrap_or(temp_c as f64) as f32;
    let humidity_pct = current
        .get("relative_humidity_2m")
        .and_then(Value::as_f64)
        .unwrap_or(0.0)
        .round()
        .clamp(0.0, 100.0) as u8;
    let code = current
        .get("weather_code")
        .and_then(Value::as_u64)
        .unwrap_or(3) as u16;
    let (condition_ko, icon) = wmo_to_ko_and_icon(code);

    let daily = v.get("daily");
    let max_arr = daily
        .and_then(|d| d.get("temperature_2m_max"))
        .and_then(Value::as_array);
    let min_arr = daily
        .and_then(|d| d.get("temperature_2m_min"))
        .and_then(Value::as_array);
    let today_max_c = max_arr
        .and_then(|a| a.first())
        .and_then(Value::as_f64)
        .unwrap_or(temp_c as f64) as f32;
    let today_min_c = min_arr
        .and_then(|a| a.first())
        .and_then(Value::as_f64)
        .unwrap_or(temp_c as f64) as f32;
    let tomorrow_max_c = max_arr
        .and_then(|a| a.get(1))
        .and_then(Value::as_f64)
        .unwrap_or(today_max_c as f64) as f32;
    let tomorrow_min_c = min_arr
        .and_then(|a| a.get(1))
        .and_then(Value::as_f64)
        .unwrap_or(today_min_c as f64) as f32;

    let upcoming = extract_upcoming_hours(&v, now_local, temp_c);

    Ok(WeatherSnapshot {
        display_name: display_name.to_string(),
        temp_c,
        apparent_c,
        humidity_pct,
        icon,
        condition_ko: condition_ko.to_string(),
        today_max_c,
        today_min_c,
        tomorrow_max_c,
        tomorrow_min_c,
        upcoming,
        pm10: None,
        pm25: None,
        air_grade_ko: "미세 -".to_string(),
        air_level: AirLevel::Unknown,
        loaded: true,
        stale: false,
    })
}

fn extract_upcoming_hours(
    v: &Value,
    now_local: DateTime<Local>,
    fallback_temp: f32,
) -> [(String, f32); 2] {
    let cur_hour_prefix = now_local.format("%Y-%m-%dT%H").to_string();
    let Some(times) = v
        .get("hourly")
        .and_then(|h| h.get("time"))
        .and_then(Value::as_array)
    else {
        return [
            (
                format!("{:02}시", (now_local.hour() + 3) % 24),
                fallback_temp,
            ),
            (
                format!("{:02}시", (now_local.hour() + 6) % 24),
                fallback_temp,
            ),
        ];
    };
    let temps = v
        .get("hourly")
        .and_then(|h| h.get("temperature_2m"))
        .and_then(Value::as_array);

    let start_idx = times
        .iter()
        .position(|t| {
            t.as_str()
                .is_some_and(|s| s.get(..13).is_some_and(|p| p >= cur_hour_prefix.as_str()))
        })
        .unwrap_or(0);

    let pick = |offset: usize| -> (String, f32) {
        let idx = (start_idx + offset).min(times.len().saturating_sub(1));
        let label = times
            .get(idx)
            .and_then(Value::as_str)
            .and_then(|s| s.get(11..13))
            .map(|hh| format!("{hh}시"))
            .unwrap_or_else(|| "--시".to_string());
        let temp = temps
            .and_then(|arr| arr.get(idx))
            .and_then(Value::as_f64)
            .unwrap_or(fallback_temp as f64) as f32;
        (label, temp)
    };

    [pick(3), pick(6)]
}

pub fn parse_air_quality_json(raw: &str) -> Result<(Option<f32>, Option<f32>)> {
    let v: Value = serde_json::from_str(raw).context("invalid Open-Meteo air-quality JSON")?;
    let current = v
        .get("current")
        .context("missing `current` in air-quality JSON")?;
    let pm10 = current.get("pm10").and_then(Value::as_f64).map(|x| x as f32);
    let pm25 = current
        .get("pm2_5")
        .and_then(Value::as_f64)
        .map(|x| x as f32);
    Ok((pm10, pm25))
}

fn curl_get(url: &str) -> Result<String> {
    let out = Command::new("/usr/bin/curl")
        .args(["-fsSL", "--connect-timeout", "5", "--max-time", "8", url])
        .output()
        .context("failed to execute /usr/bin/curl")?;
    if !out.status.success() {
        anyhow::bail!(
            "curl failed ({}): {}",
            out.status,
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    String::from_utf8(out.stdout).context("non-UTF8 curl response")
}

pub fn fetch_weather(cfg: &WeatherConfig) -> Result<WeatherSnapshot> {
    let forecast_url = format!(
        "https://api.open-meteo.com/v1/forecast?latitude={:.5}&longitude={:.5}&current=temperature_2m,relative_humidity_2m,apparent_temperature,weather_code&hourly=temperature_2m&daily=temperature_2m_max,temperature_2m_min&forecast_days=2&timezone={}",
        cfg.latitude, cfg.longitude, cfg.timezone
    );
    let raw = curl_get(&forecast_url)?;
    let mut snap = parse_forecast_json(&raw, &cfg.display_name, Local::now())?;

    if cfg.air_quality {
        let aq_url = format!(
            "https://air-quality-api.open-meteo.com/v1/air-quality?latitude={:.5}&longitude={:.5}&current=pm10,pm2_5&timezone={}",
            cfg.latitude, cfg.longitude, cfg.timezone
        );
        if let Ok(aq_raw) = curl_get(&aq_url)
            && let Ok((pm10, pm25)) = parse_air_quality_json(&aq_raw)
        {
            let (grade, level) = air_quality_grade(pm10, pm25);
            snap.pm10 = pm10;
            snap.pm25 = pm25;
            snap.air_grade_ko = grade.to_string();
            snap.air_level = level;
        }
    }

    Ok(snap)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn parses_open_meteo_forecast_and_upcoming_hours() {
        let sample = r#"{
            "current": {
                "temperature_2m": -9.2,
                "apparent_temperature": -15.1,
                "relative_humidity_2m": 43,
                "weather_code": 0
            },
            "daily": {
                "temperature_2m_max": [-8.0, -4.0],
                "temperature_2m_min": [-15.0, -14.0]
            },
            "hourly": {
                "time": [
                    "2026-12-26T15:00",
                    "2026-12-26T16:00",
                    "2026-12-26T17:00",
                    "2026-12-26T18:00",
                    "2026-12-26T19:00",
                    "2026-12-26T20:00",
                    "2026-12-26T21:00"
                ],
                "temperature_2m": [-8.5, -9.0, -9.5, -10.0, -11.0, -11.5, -12.0]
            }
        }"#;
        let now = Local.with_ymd_and_hms(2026, 12, 26, 15, 30, 0).unwrap();
        let snap = parse_forecast_json(sample, "경기도 광주시", now).unwrap();
        assert_eq!(snap.display_name, "경기도 광주시");
        assert_eq!(snap.condition_ko, "맑음");
        assert_eq!(snap.icon, WeatherIcon::Clear);
        assert_eq!(snap.humidity_pct, 43);
        assert_eq!(snap.upcoming[0].0, "18시");
        assert!((snap.upcoming[0].1 - (-10.0)).abs() < 0.01);
        assert_eq!(snap.upcoming[1].0, "21시");
        assert!((snap.upcoming[1].1 - (-12.0)).abs() < 0.01);
    }

    #[test]
    fn air_quality_uses_worse_korea_threshold() {
        let (label, level) = air_quality_grade(Some(22.0), Some(10.0));
        assert_eq!(label, "미세 좋음");
        assert_eq!(level, AirLevel::Good);

        let (label2, level2) = air_quality_grade(Some(25.0), Some(42.0));
        assert_eq!(label2, "미세 나쁨");
        assert_eq!(level2, AirLevel::Bad);
    }

    #[test]
    fn parses_open_meteo_air_quality_json() {
        let raw = r#"{"current":{"pm10":18.5,"pm2_5":9.2}}"#;
        assert_eq!(parse_air_quality_json(raw).unwrap(), (Some(18.5), Some(9.2)));
    }
}
