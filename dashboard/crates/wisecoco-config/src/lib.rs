pub mod key_action;

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub use key_action::{KeyAction, Modifier};

const DEFAULT_CONFIG_YAML: &str = include_str!("../../../dashboard.default.yaml");

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DashboardConfig {
    #[serde(default = "default_version")]
    pub version: u32,
    #[serde(default)]
    pub display: DisplayConfig,
    #[serde(default)]
    pub background: BackgroundConfig,
    #[serde(default)]
    pub gaksi: GaksiConfig,
    #[serde(default)]
    pub weather: WeatherConfig,
    #[serde(default)]
    pub usage: UsageConfig,
    #[serde(default)]
    pub macros: MacrosConfig,
}

fn default_version() -> u32 {
    1
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GlassTheme {
    pub panel_alpha: u8,
    pub macro_panel_alpha: u8,
    pub btn_top_alpha: u8,
    pub btn_bot_alpha: u8,
    pub featured_top_alpha: u8,
    pub featured_bot_alpha: u8,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DisplayConfig {
    #[serde(default = "default_width")]
    pub width: usize,
    #[serde(default = "default_height")]
    pub height: usize,
    #[serde(default = "default_font_family")]
    pub font_family: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_path: Option<String>,
    #[serde(default)]
    pub show_top_ribbon: bool,
    #[serde(default = "default_panel_opacity")]
    pub panel_opacity: f32,
    #[serde(default = "default_button_opacity")]
    pub button_opacity: f32,
}

impl DisplayConfig {
    pub fn glass_theme(&self) -> GlassTheme {
        let panel_op = self.panel_opacity.clamp(0.0, 1.0);
        let btn_op = self.button_opacity.clamp(0.0, 1.0);
        GlassTheme {
            panel_alpha: (panel_op * 255.0).round() as u8,
            macro_panel_alpha: (panel_op * 0.77 * 255.0).round() as u8,
            btn_top_alpha: (btn_op * 0.92 * 255.0).round().clamp(0.0, 255.0) as u8,
            btn_bot_alpha: (btn_op * 1.05 * 255.0).round().clamp(0.0, 255.0) as u8,
            featured_top_alpha: (btn_op * 1.11 * 255.0).round().clamp(0.0, 255.0) as u8,
            featured_bot_alpha: (btn_op * 1.22 * 255.0).round().clamp(0.0, 255.0) as u8,
        }
    }
}

impl Default for DisplayConfig {
    fn default() -> Self {
        Self {
            width: default_width(),
            height: default_height(),
            font_family: default_font_family(),
            font_path: None,
            show_top_ribbon: false,
            panel_opacity: default_panel_opacity(),
            button_opacity: default_button_opacity(),
        }
    }
}

fn default_width() -> usize {
    3840
}
fn default_height() -> usize {
    1100
}
fn default_font_family() -> String {
    "D2Coding".to_string()
}
fn default_panel_opacity() -> f32 {
    0.53
}
fn default_button_opacity() -> f32 {
    0.48
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BackgroundConfig {
    pub directory: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metadata: Option<String>,
    pub current: String,
}

impl Default for BackgroundConfig {
    fn default() -> Self {
        Self {
            directory: "assets/bg".to_string(),
            metadata: Some("assets/bg/artworks.yaml".to_string()),
            current: "angyeon-mongyudowondo.jpg".to_string(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GaksiConfig {
    pub directory: String,
    pub current: String,
    #[serde(default = "default_true")]
    pub transparent_background: bool,
}

impl Default for GaksiConfig {
    fn default() -> Self {
        Self {
            directory: "assets/gaksi".to_string(),
            current: "sull.gaksi".to_string(),
            transparent_background: true,
        }
    }
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WeatherConfig {
    #[serde(default = "default_weather_provider")]
    pub provider: String,
    #[serde(default = "default_weather_name")]
    pub display_name: String,
    #[serde(default = "default_weather_lat")]
    pub latitude: f64,
    #[serde(default = "default_weather_lon")]
    pub longitude: f64,
    #[serde(default = "default_timezone")]
    pub timezone: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub geocoding_id: Option<u64>,
    #[serde(default = "default_weather_poll")]
    pub poll_interval_sec: u64,
    #[serde(default = "default_true")]
    pub air_quality: bool,
}

impl Default for WeatherConfig {
    fn default() -> Self {
        Self {
            provider: default_weather_provider(),
            display_name: default_weather_name(),
            latitude: default_weather_lat(),
            longitude: default_weather_lon(),
            timezone: default_timezone(),
            geocoding_id: Some(1_841_810),
            poll_interval_sec: default_weather_poll(),
            air_quality: true,
        }
    }
}

fn default_weather_provider() -> String {
    "open-meteo".to_string()
}
fn default_weather_name() -> String {
    "경기도 광주시".to_string()
}
fn default_weather_lat() -> f64 {
    37.41000
}
fn default_weather_lon() -> f64 {
    127.25722
}
fn default_timezone() -> String {
    "Asia/Seoul".to_string()
}
fn default_weather_poll() -> u64 {
    600
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WeatherPreset {
    pub display_name: &'static str,
    pub admin1: &'static str,
    pub latitude: f64,
    pub longitude: f64,
    pub timezone: &'static str,
    pub geocoding_id: u64,
}

/// Verified Korean city coordinates from Open-Meteo Geocoding API (`country_code=KR`).
pub const KOREA_WEATHER_PRESETS: &[WeatherPreset] = &[
    WeatherPreset {
        display_name: "경기도 광주시",
        admin1: "경기도",
        latitude: 37.41000,
        longitude: 127.25722,
        timezone: "Asia/Seoul",
        geocoding_id: 1_841_810,
    },
    WeatherPreset {
        display_name: "서울특별시",
        admin1: "서울특별시",
        latitude: 37.56600,
        longitude: 126.97840,
        timezone: "Asia/Seoul",
        geocoding_id: 1_835_848,
    },
    WeatherPreset {
        display_name: "경기도 성남시",
        admin1: "경기도",
        latitude: 37.43861,
        longitude: 127.13778,
        timezone: "Asia/Seoul",
        geocoding_id: 1_897_000,
    },
    WeatherPreset {
        display_name: "경기도 수원시",
        admin1: "경기도",
        latitude: 37.27818,
        longitude: 127.03164,
        timezone: "Asia/Seoul",
        geocoding_id: 1_835_553,
    },
    WeatherPreset {
        display_name: "인천광역시",
        admin1: "인천광역시",
        latitude: 37.45646,
        longitude: 126.70515,
        timezone: "Asia/Seoul",
        geocoding_id: 1_843_564,
    },
    WeatherPreset {
        display_name: "부산광역시",
        admin1: "부산광역시",
        latitude: 35.10168,
        longitude: 129.03004,
        timezone: "Asia/Seoul",
        geocoding_id: 1_838_524,
    },
    WeatherPreset {
        display_name: "제주시",
        admin1: "제주특별자치도",
        latitude: 33.50972,
        longitude: 126.52194,
        timezone: "Asia/Seoul",
        geocoding_id: 1_846_266,
    },
];

#[derive(Debug, Clone, PartialEq)]
pub struct GeocodingResult {
    pub id: u64,
    pub name: String,
    pub admin1: String,
    pub country_code: String,
    pub latitude: f64,
    pub longitude: f64,
    pub timezone: String,
}

impl GeocodingResult {
    pub fn display_label(&self) -> String {
        if self.admin1.is_empty() || self.admin1 == self.name {
            self.name.clone()
        } else {
            format!("{} {}", self.admin1, self.name)
        }
    }
}

pub fn parse_geocoding_json(raw: &str) -> Result<Vec<GeocodingResult>> {
    let v: Value = serde_json::from_str(raw).context("invalid Open-Meteo geocoding JSON")?;
    let Some(arr) = v.get("results").and_then(Value::as_array) else {
        return Ok(Vec::new());
    };
    let mut results = Vec::with_capacity(arr.len());
    for item in arr {
        let Some(name) = item.get("name").and_then(Value::as_str) else {
            continue;
        };
        let Some(latitude) = item.get("latitude").and_then(Value::as_f64) else {
            continue;
        };
        let Some(longitude) = item.get("longitude").and_then(Value::as_f64) else {
            continue;
        };
        results.push(GeocodingResult {
            id: item.get("id").and_then(Value::as_u64).unwrap_or(0),
            name: name.to_string(),
            admin1: item
                .get("admin1")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            country_code: item
                .get("country_code")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            latitude,
            longitude,
            timezone: item
                .get("timezone")
                .and_then(Value::as_str)
                .unwrap_or("Asia/Seoul")
                .to_string(),
        });
    }
    // Prefer South Korean results at the top while preserving Open-Meteo relevance order.
    results.sort_by_key(|r| if r.country_code == "KR" { 0u8 } else { 1u8 });
    Ok(results)
}

pub fn search_open_meteo_locations(query: &str) -> Result<Vec<GeocodingResult>> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    let out = Command::new("/usr/bin/curl")
        .args([
            "-fsSLG",
            "--connect-timeout",
            "5",
            "--max-time",
            "8",
            "https://geocoding-api.open-meteo.com/v1/search",
            "--data-urlencode",
            &format!("name={trimmed}"),
            "--data-urlencode",
            "count=12",
            "--data-urlencode",
            "language=ko",
            "--data-urlencode",
            "format=json",
        ])
        .output()
        .context("failed to execute /usr/bin/curl")?;
    if !out.status.success() {
        anyhow::bail!(
            "geocoding request failed ({}): {}",
            out.status,
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    let raw = String::from_utf8(out.stdout).context("non-UTF8 geocoding response")?;
    parse_geocoding_json(&raw)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UsageCommandConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    pub command: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UsageConfig {
    #[serde(default = "default_usage_poll")]
    pub poll_interval_sec: u64,
    #[serde(default = "default_usage_timeout")]
    pub timeout_sec: u64,
    pub antigravity: UsageCommandConfig,
    pub grokbuild: UsageCommandConfig,
}

impl Default for UsageConfig {
    fn default() -> Self {
        Self {
            poll_interval_sec: default_usage_poll(),
            timeout_sec: default_usage_timeout(),
            antigravity: UsageCommandConfig {
                enabled: true,
                command: vec!["agy".to_string(), "usage".to_string(), "--json".to_string()],
            },
            grokbuild: UsageCommandConfig {
                enabled: true,
                command: vec!["grok".to_string(), "usage".to_string(), "--json".to_string()],
            },
        }
    }
}

fn merge_path_entries<I: IntoIterator<Item = String>>(entries: I) -> String {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for entry in entries {
        let trimmed = entry.trim();
        if trimmed.is_empty() {
            continue;
        }
        let s = trimmed.to_string();
        if seen.insert(s.clone()) {
            out.push(s);
        }
    }
    out.join(":")
}

/// Returns the process `PATH` enriched with common user and Homebrew tool directories so
/// GUI/LaunchAgent runs can invoke CLI commands such as `agy` and `grok` without absolute paths.
pub fn augmented_path() -> &'static str {
    static PATH_CACHE: OnceLock<String> = OnceLock::new();
    PATH_CACHE.get_or_init(|| {
        let mut entries: Vec<String> = std::env::var("PATH")
            .unwrap_or_default()
            .split(':')
            .map(ToOwned::to_owned)
            .collect();

        if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
            entries.push(home.join(".local/bin").to_string_lossy().into_owned());
            entries.push(home.join(".grok/bin").to_string_lossy().into_owned());
        }
        for dir in [
            "/opt/homebrew/bin",
            "/opt/homebrew/sbin",
            "/usr/local/bin",
            "/Applications/cmux.app/Contents/Resources/bin",
            "/usr/bin",
            "/bin",
            "/usr/sbin",
            "/sbin",
        ] {
            entries.push(dir.to_string());
        }

        merge_path_entries(entries)
    })
}

/// Resolves a CLI command against `augmented_path()`, falling back to basename lookup when an
/// absolute path does not exist on the current machine.
pub fn resolve_command_binary(bin: &str) -> String {
    let p = Path::new(bin);
    if p.is_file() {
        return bin.to_string();
    }
    let name = if bin.contains('/') {
        let Some(name) = p.file_name().and_then(|s| s.to_str()) else {
            return bin.to_string();
        };
        name
    } else {
        bin
    };
    for dir in augmented_path().split(':') {
        let cand = Path::new(dir).join(name);
        if cand.is_file() {
            return cand.to_string_lossy().into_owned();
        }
    }
    name.to_string()
}

fn default_usage_poll() -> u64 {
    60
}
fn default_usage_timeout() -> u64 {
    15
}

/// Splits a shell-style command line into argv tokens (respecting single/double quotes and `\`).
pub fn parse_command_line(raw: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut cur = String::new();
    let mut in_token = false;
    let mut quote: Option<char> = None;
    let mut chars = raw.chars().peekable();

    while let Some(ch) = chars.next() {
        match quote {
            Some('\'') => {
                if ch == '\'' {
                    quote = None;
                } else {
                    cur.push(ch);
                }
            }
            Some('"') => {
                if ch == '"' {
                    quote = None;
                } else if ch == '\\'
                    && let Some(&next) = chars.peek()
                    && matches!(next, '"' | '\\' | '$' | '`')
                {
                    cur.push(chars.next().unwrap_or(next));
                } else {
                    cur.push(ch);
                }
            }
            Some(_) => quote = None,
            None => match ch {
                '\'' | '"' => {
                    quote = Some(ch);
                    in_token = true;
                }
                '\\' => {
                    if let Some(next) = chars.next() {
                        cur.push(next);
                        in_token = true;
                    }
                }
                c if c.is_whitespace() => {
                    if in_token {
                        args.push(std::mem::take(&mut cur));
                        in_token = false;
                    }
                }
                c => {
                    cur.push(c);
                    in_token = true;
                }
            },
        }
    }
    if in_token {
        args.push(cur);
    }
    args
}

/// Formats argv tokens back into a single editable command string, quoting tokens with spaces.
pub fn format_command_line(args: &[String]) -> String {
    args.iter()
        .map(|arg| {
            if arg.is_empty()
                || arg
                    .chars()
                    .any(|c| c.is_whitespace() || matches!(c, '"' | '\'' | '\\'))
            {
                let escaped = arg.replace('\\', "\\\\").replace('"', "\\\"");
                format!("\"{escaped}\"")
            } else {
                arg.clone()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MacroGridConfig {
    #[serde(default = "default_cols")]
    pub columns: usize,
    #[serde(default = "default_rows")]
    pub rows: usize,
    #[serde(default)]
    pub show_badge_row: bool,
}

impl Default for MacroGridConfig {
    fn default() -> Self {
        Self {
            columns: default_cols(),
            rows: default_rows(),
            show_badge_row: false,
        }
    }
}

fn default_cols() -> usize {
    4
}
fn default_rows() -> usize {
    5
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MacroButton {
    pub label: String,
    #[serde(default)]
    pub subtitle: String,
    #[serde(default = "default_accent_hex")]
    pub accent: String,
    #[serde(default)]
    pub featured: bool,
    pub action: KeyAction,
}

fn default_accent_hex() -> String {
    "#4CC2FF".to_string()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MacroTab {
    pub id: String,
    pub label: String,
    #[serde(default = "default_accent_hex")]
    pub accent: String,
    #[serde(default)]
    pub buttons: Vec<MacroButton>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MacrosConfig {
    #[serde(default = "default_active_tab")]
    pub active_tab: String,
    #[serde(default)]
    pub grid: MacroGridConfig,
    #[serde(default)]
    pub tabs: Vec<MacroTab>,
}

impl Default for MacrosConfig {
    fn default() -> Self {
        Self {
            active_tab: default_active_tab(),
            grid: MacroGridConfig::default(),
            tabs: Vec::new(),
        }
    }
}

fn default_active_tab() -> String {
    "common".to_string()
}

impl DashboardConfig {
    pub fn default_config() -> Result<Self> {
        serde_yaml_ng::from_str(DEFAULT_CONFIG_YAML)
            .context("failed to parse embedded dashboard.default.yaml")
    }

    pub fn active_tab_index(&self) -> usize {
        self.macros
            .tabs
            .iter()
            .position(|t| t.id == self.macros.active_tab)
            .unwrap_or(0)
    }
}

pub fn default_config_path() -> PathBuf {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    home.join(".config/wisecoco14/dashboard.yaml")
}

pub fn load_or_init(path: &Path, save_if_missing: bool) -> Result<DashboardConfig> {
    if path.exists() {
        let raw = fs::read_to_string(path)
            .with_context(|| format!("failed to read config {}", path.display()))?;
        let cfg: DashboardConfig = serde_yaml_ng::from_str(&raw)
            .with_context(|| format!("failed to parse YAML config {}", path.display()))?;
        return Ok(cfg);
    }

    let cfg = DashboardConfig::default_config()?;
    if save_if_missing {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .with_context(|| format!("failed to create config dir {}", parent.display()))?;
        }
        fs::write(path, DEFAULT_CONFIG_YAML)
            .with_context(|| format!("failed to write default config {}", path.display()))?;
    }
    Ok(cfg)
}

pub fn save_atomic(path: &Path, cfg: &DashboardConfig) -> Result<()> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent)
        .with_context(|| format!("failed to create config dir {}", parent.display()))?;

    let yaml = serde_yaml_ng::to_string(cfg).context("failed to serialize DashboardConfig")?;
    let file_name = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("dashboard.yaml");
    let tmp_path = parent.join(format!(".{file_name}.tmp.{}", std::process::id()));
    fs::write(&tmp_path, yaml)
        .with_context(|| format!("failed to write temp config {}", tmp_path.display()))?;
    fs::rename(&tmp_path, path)
        .with_context(|| format!("failed to replace config {}", path.display()))?;
    Ok(())
}

/// Parses `#RRGGBB` or `RRGGBB` into `[R, G, B]`.
pub fn parse_hex_rgb(hex: &str) -> [u8; 3] {
    let clean = hex.trim().trim_start_matches('#');
    if clean.len() == 6
        && let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&clean[0..2], 16),
            u8::from_str_radix(&clean[2..4], 16),
            u8::from_str_radix(&clean[4..6], 16),
        )
    {
        return [r, g, b];
    }
    [0x4C, 0xC2, 0xFF]
}

#[derive(Debug, Clone)]
pub struct ArtworkEntry {
    pub filename: String,
    pub path: PathBuf,
    pub title_ko: String,
    pub artist_ko: String,
    pub year: String,
}

#[derive(Debug, Default, Deserialize)]
struct ArtworkArtist {
    #[serde(default)]
    name: String,
    #[serde(default)]
    name_ko: String,
}

#[derive(Debug, Deserialize)]
struct ArtworksYaml {
    #[serde(default)]
    artworks: Vec<ArtworkMeta>,
}

#[derive(Debug, Deserialize)]
struct ArtworkMeta {
    #[serde(default)]
    title_ko: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    artist: ArtworkArtist,
    #[serde(default)]
    year: String,
    #[serde(default)]
    local_files: Vec<String>,
}

fn parse_artworks_metadata(raw: &str, dir: &Path, seen: &mut HashSet<String>) -> Vec<ArtworkEntry> {
    let Ok(parsed) = serde_yaml_ng::from_str::<ArtworksYaml>(raw) else {
        return Vec::new();
    };
    let mut entries = Vec::new();
    for art in parsed.artworks {
        let label = if art.title_ko.is_empty() {
            art.title
        } else {
            art.title_ko
        };
        let artist_ko = if art.artist.name_ko.is_empty() {
            art.artist.name
        } else {
            art.artist.name_ko
        };
        for file in art.local_files {
            let p = dir.join(&file);
            if p.is_file() && seen.insert(file.clone()) {
                entries.push(ArtworkEntry {
                    filename: file,
                    path: p,
                    title_ko: label.clone(),
                    artist_ko: artist_ko.clone(),
                    year: art.year.clone(),
                });
            }
        }
    }
    entries
}

pub fn resolve_asset_dir(configured: &str, subdir: &str) -> PathBuf {
    let cfg_path = PathBuf::from(configured);
    if cfg_path.is_dir() {
        return cfg_path;
    }

    if let Some(env_root) = std::env::var_os("WISECOCO_ASSETS_DIR") {
        let p = PathBuf::from(env_root).join(subdir);
        if p.is_dir() {
            return p;
        }
    }

    if let Ok(exe) = std::env::current_exe()
        && let Some(exe_dir) = exe.parent()
    {
        // Inside WisecocoBar.app/Contents/MacOS/ -> ../Resources/assets/<subdir>
        let bundled = exe_dir.join("../Resources/assets").join(subdir);
        if bundled.is_dir() {
            return bundled;
        }
        // Dev layout: dashboard/target/{debug,release}/ -> ../../../assets/<subdir>
        let repo_dev = exe_dir.join("../../../assets").join(subdir);
        if repo_dev.is_dir() {
            return repo_dev;
        }
        // Test binary layout: dashboard/target/debug/deps/ -> ../../../../assets/<subdir>
        let repo_test = exe_dir.join("../../../../assets").join(subdir);
        if repo_test.is_dir() {
            return repo_test;
        }
    }

    if let Some(home) = std::env::var_os("HOME") {
        let app_support = PathBuf::from(home)
            .join("Library/Application Support/WisecocoBar/assets")
            .join(subdir);
        if app_support.is_dir() {
            return app_support;
        }
    }

    for rel in ["assets", "../assets", "../../assets", "../../../assets"] {
        let candidate = PathBuf::from(rel).join(subdir);
        if candidate.is_dir() {
            return candidate;
        }
    }

    cfg_path
}

pub fn discover_backgrounds(cfg: &BackgroundConfig) -> Vec<ArtworkEntry> {
    let dir = resolve_asset_dir(&cfg.directory, "bg");
    let mut entries = Vec::new();
    let mut seen = HashSet::new();

    let meta_path = cfg
        .metadata
        .as_deref()
        .map(PathBuf::from)
        .filter(|p| p.is_file())
        .unwrap_or_else(|| dir.join("artworks.yaml"));

    if let Ok(raw) = fs::read_to_string(&meta_path) {
        entries.extend(parse_artworks_metadata(&raw, &dir, &mut seen));
    }

    if let Ok(rd) = fs::read_dir(dir) {
        let mut extras: Vec<(String, PathBuf)> = rd
            .flatten()
            .filter_map(|e| {
                let path = e.path();
                if !path.is_file() {
                    return None;
                }
                let ext = path.extension()?.to_str()?.to_ascii_lowercase();
                if !matches!(ext.as_str(), "jpg" | "jpeg" | "png" | "webp") {
                    return None;
                }
                let name = path.file_name()?.to_str()?.to_string();
                if seen.contains(&name) {
                    return None;
                }
                Some((name, path))
            })
            .collect();
        extras.sort_by(|a, b| a.0.cmp(&b.0));
        for (filename, path) in extras {
            let stem = Path::new(&filename)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or(&filename)
                .to_string();
            entries.push(ArtworkEntry {
                filename,
                path,
                title_ko: stem,
                artist_ko: String::new(),
                year: String::new(),
            });
        }
    }

    entries
}

#[derive(Debug, Clone)]
pub struct GaksiEntry {
    pub filename: String,
    pub path: PathBuf,
}

fn gaksi_sort_rank(stem: &str) -> u8 {
    match stem.to_ascii_lowercase().as_str() {
        "sull" => 0,
        "ka" => 1,
        "jang" => 2,
        _ => 10,
    }
}

pub fn discover_gaksi_characters(cfg: &GaksiConfig) -> Vec<GaksiEntry> {
    let dir = resolve_asset_dir(&cfg.directory, "gaksi");
    let Ok(rd) = fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut entries: Vec<(u8, GaksiEntry)> = Vec::new();
    for e in rd.flatten() {
        let path = e.path();
        if !path.is_file() {
            continue;
        }
        let Some(ext) = path.extension().and_then(|s| s.to_str()) else {
            continue;
        };
        if !matches!(ext.to_ascii_lowercase().as_str(), "gaksi" | "zip") {
            continue;
        }
        let Some(filename) = path.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or(filename);
        entries.push((
            gaksi_sort_rank(stem),
            GaksiEntry {
                filename: filename.to_string(),
                path,
            },
        ));
    }
    entries.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.filename.cmp(&b.1.filename)));
    entries.into_iter().map(|(_, e)| e).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_parses_all_four_tabs_with_twenty_buttons() {
        let cfg = DashboardConfig::default_config().unwrap();
        assert!(!cfg.display.show_top_ribbon);
        assert!((cfg.display.panel_opacity - 0.53).abs() < 1e-4);
        assert!((cfg.display.button_opacity - 0.48).abs() < 1e-4);
        assert_eq!(cfg.background.current, "angyeon-mongyudowondo.jpg");
        assert_eq!(cfg.usage.timeout_sec, 15);
        assert_eq!(cfg.usage.antigravity.command, vec!["agy", "usage", "--json"]);
        assert_eq!(cfg.usage.grokbuild.command, vec!["grok", "usage", "--json"]);
        assert_eq!(cfg.weather.display_name, "경기도 광주시");
        assert_eq!(cfg.macros.grid.columns, 4);
        assert_eq!(cfg.macros.grid.rows, 5);
        assert!(!cfg.macros.grid.show_badge_row);
        assert_eq!(cfg.macros.tabs.len(), 4);
        for tab in &cfg.macros.tabs {
            assert_eq!(
                tab.buttons.len(),
                20,
                "tab `{}` must have 20 buttons",
                tab.id
            );
        }
    }

    #[test]
    fn merge_path_entries_deduplicates_preserving_order() {
        let merged = merge_path_entries([
            "/opt/homebrew/bin".to_string(),
            "".to_string(),
            "/usr/bin".to_string(),
            "/opt/homebrew/bin".to_string(),
            " /usr/local/bin ".to_string(),
        ]);
        assert_eq!(merged, "/opt/homebrew/bin:/usr/bin:/usr/local/bin");
    }

    #[test]
    fn augmented_path_contains_standard_tool_dirs() {
        let path = augmented_path();
        for dir in ["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin"] {
            assert!(
                path.split(':').any(|p| p == dir),
                "expected `{dir}` in augmented PATH `{path}`"
            );
        }
    }

    #[test]
    fn yaml_round_trip_preserves_state_fields() {
        let mut cfg = DashboardConfig::default_config().unwrap();
        cfg.background.current = "monet-water-lilies-morning-01.jpg".to_string();
        cfg.gaksi.current = "ka.gaksi".to_string();
        cfg.macros.active_tab = "antigravity".to_string();

        let serialized = serde_yaml_ng::to_string(&cfg).unwrap();
        let decoded: DashboardConfig = serde_yaml_ng::from_str(&serialized).unwrap();
        assert_eq!(
            decoded.background.current,
            "monet-water-lilies-morning-01.jpg"
        );
        assert_eq!(decoded.gaksi.current, "ka.gaksi");
        assert_eq!(decoded.macros.active_tab, "antigravity");
        assert_eq!(decoded.active_tab_index(), 2);
    }

    #[test]
    fn hex_rgb_parses_valid_and_falls_back() {
        assert_eq!(parse_hex_rgb("#3DD68C"), [0x3D, 0xD6, 0x8C]);
        assert_eq!(parse_hex_rgb("F26D7D"), [0xF2, 0x6D, 0x7D]);
        assert_eq!(parse_hex_rgb("invalid"), [0x4C, 0xC2, 0xFF]);
    }

    #[test]
    fn save_atomic_round_trips_on_temp_file() {
        let dir = std::env::temp_dir().join(format!("wisecoco_cfg_test_{}", std::process::id()));
        let path = dir.join("dashboard.yaml");
        let cfg = DashboardConfig::default_config().unwrap();
        save_atomic(&path, &cfg).unwrap();
        let loaded = load_or_init(&path, false).unwrap();
        assert_eq!(loaded.weather.geocoding_id, Some(1_841_810));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn glass_theme_clamps_out_of_range_opacity_values() {
        let low = DisplayConfig {
            panel_opacity: -0.2,
            button_opacity: -1.0,
            ..DisplayConfig::default()
        }
        .glass_theme();
        assert_eq!(low.panel_alpha, 0);
        assert_eq!(low.macro_panel_alpha, 0);
        assert_eq!(low.btn_top_alpha, 0);
        assert_eq!(low.featured_bot_alpha, 0);

        let high = DisplayConfig {
            panel_opacity: 1.5,
            button_opacity: 2.0,
            ..DisplayConfig::default()
        }
        .glass_theme();
        assert_eq!(high.panel_alpha, 255);
        assert_eq!(high.btn_top_alpha, 235);
        assert_eq!(high.btn_bot_alpha, 255);
        assert_eq!(high.featured_top_alpha, 255);
        assert_eq!(high.featured_bot_alpha, 255);
    }

    #[test]
    fn resolve_asset_dir_prefers_existing_configured_dir() {
        let dir = std::env::temp_dir().join(format!("wisecoco_asset_test_{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let resolved = resolve_asset_dir(&dir.to_string_lossy(), "bg");
        assert_eq!(resolved, dir);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn resolve_asset_dir_falls_back_when_configured_missing() {
        let missing = "/nonexistent/wisecoco14/assets/bg";
        let resolved = resolve_asset_dir(missing, "bg");
        assert!(
            resolved.is_dir(),
            "expected fallback bg dir to exist, got {}",
            resolved.display()
        );
    }

    #[test]
    fn glass_theme_default_matches_tuned_values() {
        let t = DisplayConfig::default().glass_theme();
        assert_eq!(t.panel_alpha, 135);
        assert_eq!(t.macro_panel_alpha, 104);
        assert_eq!(t.btn_top_alpha, 113);
        assert_eq!(t.btn_bot_alpha, 129);
        assert_eq!(t.featured_top_alpha, 136);
        assert_eq!(t.featured_bot_alpha, 149);
    }

    #[test]
    fn parses_geocoding_json_and_sorts_kr_first() {
        let sample = r#"{
            "results": [
                {
                    "id": 1,
                    "name": "Gwangju",
                    "admin1": "Virginia",
                    "country_code": "US",
                    "latitude": 38.0,
                    "longitude": -78.0,
                    "timezone": "America/New_York"
                },
                {
                    "id": 1841810,
                    "name": "광주시",
                    "admin1": "경기도",
                    "country_code": "KR",
                    "latitude": 37.41,
                    "longitude": 127.25722,
                    "timezone": "Asia/Seoul"
                }
            ]
        }"#;
        let parsed = parse_geocoding_json(sample).unwrap();
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].id, 1_841_810);
        assert_eq!(parsed[0].display_label(), "경기도 광주시");
        assert_eq!(parsed[1].country_code, "US");

        let empty = parse_geocoding_json("{}").unwrap();
        assert!(empty.is_empty());
    }

    #[test]
    fn parses_and_formats_command_line_with_spaces() {
        let raw = r#""/Applications/My App/cli" usage --json --label "two words""#;
        let args = parse_command_line(raw);
        assert_eq!(
            args,
            vec!["/Applications/My App/cli", "usage", "--json", "--label", "two words"]
        );
        let formatted = format_command_line(&args);
        assert_eq!(formatted, raw);
        assert_eq!(parse_command_line(&formatted), args);
    }

    #[test]
    fn parses_artwork_artist_and_year_metadata() {
        let dir =
            std::env::temp_dir().join(format!("wisecoco_art_meta_test_{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let img_path = dir.join("test-art.jpg");
        fs::write(&img_path, b"jpg").unwrap();

        let yaml = r#"
artworks:
  - title: "Water Lilies"
    title_ko: "수련"
    artist:
      name: "Claude Monet"
      name_ko: "클로드 모네"
    year: "c. 1915-1926"
    local_files:
      - test-art.jpg
"#;
        let mut seen = HashSet::new();
        let items = parse_artworks_metadata(yaml, &dir, &mut seen);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].title_ko, "수련");
        assert_eq!(items[0].artist_ko, "클로드 모네");
        assert_eq!(items[0].year, "c. 1915-1926");
        let _ = fs::remove_dir_all(&dir);
    }
}
