use std::collections::HashMap;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::slider::{SliderEvent, SliderState};
use gpui_kit::component::{ActiveTheme, Icon, IconName, Sizable, StyledExt, TitleBar, WindowExt};
use gpui_kit::{
    App, AppContext, Context, Entity, InteractiveElement, IntoElement, ParentElement, Render,
    RenderImage, StatefulInteractiveElement, Styled, Subscription, Task, Window, div,
    prelude::FluentBuilder, px, rgb,
};
use wisecoco_config::key_action::KeyAction;
use wisecoco_config::{
    ArtworkEntry, DashboardConfig, GaksiEntry, GeocodingResult, discover_backgrounds,
    discover_gaksi_characters, format_command_line, load_or_init, parse_command_line, save_atomic,
    search_open_meteo_locations,
};

use crate::login_item::{self, LoginItemState};
use crate::pages;
use crate::thumbnails::{decode_grid_thumb, decode_preview_banner};
use crate::{CloseWindow, ReloadConfig, SaveNow};

pub const ACCENT_SWATCHES: &[&str] = &[
    "#4CC2FF", "#A48BFF", "#3DD68C", "#38D4C8", "#F2B84B", "#F26D7D",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsPageId {
    DisplayAndBackground,
    Gaksi,
    Weather,
    Usage,
    Macros,
}

impl SettingsPageId {
    pub const ALL: [SettingsPageId; 5] = [
        SettingsPageId::DisplayAndBackground,
        SettingsPageId::Gaksi,
        SettingsPageId::Weather,
        SettingsPageId::Usage,
        SettingsPageId::Macros,
    ];

    pub fn label(self) -> &'static str {
        match self {
            SettingsPageId::DisplayAndBackground => "화면 · 배경",
            SettingsPageId::Gaksi => "각시 캐릭터",
            SettingsPageId::Weather => "날씨 · 미세먼지",
            SettingsPageId::Usage => "AI 사용량",
            SettingsPageId::Macros => "매크로 패드",
        }
    }

    pub fn icon(self) -> IconName {
        match self {
            SettingsPageId::DisplayAndBackground => IconName::Palette,
            SettingsPageId::Gaksi => IconName::Bot,
            SettingsPageId::Weather => IconName::Sun,
            SettingsPageId::Usage => IconName::Cpu,
            SettingsPageId::Macros => IconName::LayoutDashboard,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SaveStatus {
    Saved,
    Pending,
    Error(String),
}

#[derive(Debug, Clone)]
pub enum UsageTestState {
    Idle,
    Running,
    Ok(String),
    Err(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UsageTarget {
    Antigravity,
    GrokBuild,
}

pub struct SettingsApp {
    pub config_path: PathBuf,
    pub config: DashboardConfig,
    pub active_page: SettingsPageId,
    pub save_status: SaveStatus,
    save_generation: u64,
    _save_task: Option<Task<()>>,
    pub is_syncing: bool,

    // Discovered assets & thumbnails
    pub backgrounds: Vec<ArtworkEntry>,
    pub thumbnails: HashMap<String, Arc<RenderImage>>,
    pub selected_preview: Option<(String, Arc<RenderImage>)>,
    pub bg_thumb_gen: u64,
    _thumb_task: Option<Task<()>>,
    _preview_task: Option<Task<()>>,
    pub gaksis: Vec<GaksiEntry>,

    // Weather search state
    pub weather_searching: bool,
    pub weather_search_error: Option<String>,
    pub weather_results: Vec<GeocodingResult>,
    _weather_search_task: Option<Task<()>>,

    // Usage command test state
    pub agy_test: UsageTestState,
    pub grok_test: UsageTestState,
    _agy_test_task: Option<Task<()>>,
    _grok_test_task: Option<Task<()>>,

    // Login item state
    pub login_item_state: LoginItemState,
    pub login_item_busy: bool,
    pub login_item_error: Option<String>,
    _login_item_task: Option<Task<()>>,

    // Macro editor selection
    pub selected_tab_idx: usize,
    pub selected_btn_idx: Option<usize>,

    // Persistent controls: Display & Background
    pub panel_opacity_slider: Entity<SliderState>,
    pub button_opacity_slider: Entity<SliderState>,
    pub font_family_input: Entity<InputState>,
    pub font_path_input: Entity<InputState>,
    pub bg_dir_input: Entity<InputState>,
    pub bg_filter_input: Entity<InputState>,

    // Persistent controls: Gaksi
    pub gaksi_dir_input: Entity<InputState>,

    // Persistent controls: Weather
    pub weather_search_input: Entity<InputState>,
    pub weather_name_input: Entity<InputState>,
    pub weather_lat_input: Entity<InputState>,
    pub weather_lon_input: Entity<InputState>,
    pub weather_tz_input: Entity<InputState>,
    pub weather_poll_input: Entity<InputState>,

    // Persistent controls: Usage
    pub usage_poll_input: Entity<InputState>,
    pub usage_timeout_input: Entity<InputState>,
    pub agy_cmd_input: Entity<InputState>,
    pub grok_cmd_input: Entity<InputState>,

    // Persistent controls: Macros
    pub tab_label_input: Entity<InputState>,
    pub tab_id_input: Entity<InputState>,
    pub tab_accent_input: Entity<InputState>,
    pub btn_label_input: Entity<InputState>,
    pub btn_subtitle_input: Entity<InputState>,
    pub btn_accent_input: Entity<InputState>,
    pub btn_action_value_input: Entity<InputState>,

    _subscriptions: Vec<Subscription>,
}

impl SettingsApp {
    pub fn new(config_path: PathBuf, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let (config, initial_status) = match load_or_init(&config_path, true) {
            Ok(cfg) => (cfg, SaveStatus::Saved),
            Err(err) => {
                eprintln!("[wisecoco-settings] failed to load {}: {err:#}", config_path.display());
                let fallback = DashboardConfig::default_config().unwrap_or_else(|_| DashboardConfig {
                    version: 1,
                    display: Default::default(),
                    background: Default::default(),
                    gaksi: Default::default(),
                    weather: Default::default(),
                    usage: Default::default(),
                    macros: Default::default(),
                });
                (fallback, SaveStatus::Error(format!("불러오기 실패: {err}")))
            }
        };

        let selected_tab_idx = config.active_tab_index();
        let selected_btn_idx = config
            .macros
            .tabs
            .get(selected_tab_idx)
            .and_then(|t| if t.buttons.is_empty() { None } else { Some(0) });

        let panel_opacity_slider = cx.new(|_| {
            SliderState::new()
                .min(0.0)
                .max(1.0)
                .step(0.01)
                .default_value(config.display.panel_opacity.clamp(0.0, 1.0))
        });
        let button_opacity_slider = cx.new(|_| {
            SliderState::new()
                .min(0.0)
                .max(1.0)
                .step(0.01)
                .default_value(config.display.button_opacity.clamp(0.0, 1.0))
        });

        let font_family_input =
            cx.new(|cx| InputState::new(window, cx).default_value(config.display.font_family.clone()));
        let font_path_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("비워두면 D2Coding 자동 탐색")
                .default_value(config.display.font_path.clone().unwrap_or_default())
        });
        let bg_dir_input =
            cx.new(|cx| InputState::new(window, cx).default_value(config.background.directory.clone()));
        let bg_filter_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("명화 제목, 작가, 파일명 검색...")
        });

        let gaksi_dir_input =
            cx.new(|cx| InputState::new(window, cx).default_value(config.gaksi.directory.clone()));

        let weather_search_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("도시명 검색 (예: 광주시, 성남시, Seoul, Busan)")
        });
        let weather_name_input =
            cx.new(|cx| InputState::new(window, cx).default_value(config.weather.display_name.clone()));
        let weather_lat_input = cx.new(|cx| {
            InputState::new(window, cx).default_value(format!("{:.5}", config.weather.latitude))
        });
        let weather_lon_input = cx.new(|cx| {
            InputState::new(window, cx).default_value(format!("{:.5}", config.weather.longitude))
        });
        let weather_tz_input =
            cx.new(|cx| InputState::new(window, cx).default_value(config.weather.timezone.clone()));
        let weather_poll_input = cx.new(|cx| {
            InputState::new(window, cx).default_value(config.weather.poll_interval_sec.to_string())
        });

        let usage_poll_input = cx.new(|cx| {
            InputState::new(window, cx).default_value(config.usage.poll_interval_sec.to_string())
        });
        let usage_timeout_input = cx.new(|cx| {
            InputState::new(window, cx).default_value(config.usage.timeout_sec.to_string())
        });
        let agy_cmd_input = cx.new(|cx| {
            InputState::new(window, cx).default_value(format_command_line(&config.usage.antigravity.command))
        });
        let grok_cmd_input = cx.new(|cx| {
            InputState::new(window, cx).default_value(format_command_line(&config.usage.grokbuild.command))
        });

        let tab_label_input = cx.new(|cx| InputState::new(window, cx).placeholder("탭 이름"));
        let tab_id_input = cx.new(|cx| InputState::new(window, cx).placeholder("tab-id"));
        let tab_accent_input = cx.new(|cx| InputState::new(window, cx).placeholder("#4CC2FF"));
        let btn_label_input = cx.new(|cx| InputState::new(window, cx).placeholder("버튼 라벨"));
        let btn_subtitle_input = cx.new(|cx| InputState::new(window, cx).placeholder("보조 설명"));
        let btn_accent_input = cx.new(|cx| InputState::new(window, cx).placeholder("#4CC2FF"));
        let btn_action_value_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("텍스트 또는 키 이름"));

        let mut app = Self {
            config_path,
            config,
            active_page: SettingsPageId::DisplayAndBackground,
            save_status: initial_status,
            save_generation: 0,
            _save_task: None,
            is_syncing: false,
            backgrounds: Vec::new(),
            thumbnails: HashMap::new(),
            selected_preview: None,
            bg_thumb_gen: 0,
            _thumb_task: None,
            _preview_task: None,
            gaksis: Vec::new(),
            weather_searching: false,
            weather_search_error: None,
            weather_results: Vec::new(),
            _weather_search_task: None,
            agy_test: UsageTestState::Idle,
            grok_test: UsageTestState::Idle,
            _agy_test_task: None,
            _grok_test_task: None,
            login_item_state: LoginItemState::Loading,
            login_item_busy: false,
            login_item_error: None,
            _login_item_task: None,
            selected_tab_idx,
            selected_btn_idx,
            panel_opacity_slider,
            button_opacity_slider,
            font_family_input,
            font_path_input,
            bg_dir_input,
            bg_filter_input,
            gaksi_dir_input,
            weather_search_input,
            weather_name_input,
            weather_lat_input,
            weather_lon_input,
            weather_tz_input,
            weather_poll_input,
            usage_poll_input,
            usage_timeout_input,
            agy_cmd_input,
            grok_cmd_input,
            tab_label_input,
            tab_id_input,
            tab_accent_input,
            btn_label_input,
            btn_subtitle_input,
            btn_accent_input,
            btn_action_value_input,
            _subscriptions: Vec::new(),
        };

        app.subscribe_controls(window, cx);
        app.sync_macro_inputs(window, cx);
        app.reload_backgrounds(cx);
        app.reload_gaksis(cx);
        app.refresh_login_item_status(cx);
        app
    }

    fn subscribe_controls(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut subs = Vec::new();

        subs.push(cx.subscribe(
            &self.panel_opacity_slider,
            |this, _, event: &SliderEvent, cx| {
                if this.is_syncing {
                    return;
                }
                if let SliderEvent::Change(val) = event {
                    let v = val.end().clamp(0.0, 1.0);
                    if (this.config.display.panel_opacity - v).abs() > 1e-4 {
                        this.config.display.panel_opacity = (v * 100.0).round() / 100.0;
                        this.schedule_save(cx);
                        cx.notify();
                    }
                }
            },
        ));

        subs.push(cx.subscribe(
            &self.button_opacity_slider,
            |this, _, event: &SliderEvent, cx| {
                if this.is_syncing {
                    return;
                }
                if let SliderEvent::Change(val) = event {
                    let v = val.end().clamp(0.0, 1.0);
                    if (this.config.display.button_opacity - v).abs() > 1e-4 {
                        this.config.display.button_opacity = (v * 100.0).round() / 100.0;
                        this.schedule_save(cx);
                        cx.notify();
                    }
                }
            },
        ));

        subs.push(cx.subscribe(&self.bg_filter_input, |_, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        }));

        macro_rules! on_change {
            ($field:expr, |$this:ident, $val:ident, $cx:ident| $body:block) => {
                subs.push(cx.subscribe(&$field, |$this, input, event: &InputEvent, $cx| {
                    if $this.is_syncing {
                        return;
                    }
                    if matches!(event, InputEvent::Change) {
                        let $val = input.read($cx).value().to_string();
                        $body
                    }
                }));
            };
        }

        on_change!(self.font_family_input, |this, val, cx| {
            this.config.display.font_family = val;
            this.schedule_save(cx);
        });
        on_change!(self.font_path_input, |this, val, cx| {
            let trimmed = val.trim();
            this.config.display.font_path = if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_string())
            };
            this.schedule_save(cx);
        });
        on_change!(self.bg_dir_input, |this, val, cx| {
            this.config.background.directory = val;
            this.schedule_save(cx);
        });
        on_change!(self.gaksi_dir_input, |this, val, cx| {
            this.config.gaksi.directory = val;
            this.schedule_save(cx);
        });

        subs.push(cx.subscribe(
            &self.weather_search_input,
            |this, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.run_weather_search(cx);
                }
            },
        ));

        on_change!(self.weather_name_input, |this, val, cx| {
            this.config.weather.display_name = val;
            this.schedule_save(cx);
        });
        on_change!(self.weather_lat_input, |this, val, cx| {
            if let Ok(lat) = val.trim().parse::<f64>()
                && (-90.0..=90.0).contains(&lat)
            {
                this.config.weather.latitude = lat;
                this.config.weather.geocoding_id = None;
                this.schedule_save(cx);
                cx.notify();
            }
        });
        on_change!(self.weather_lon_input, |this, val, cx| {
            if let Ok(lon) = val.trim().parse::<f64>()
                && (-180.0..=180.0).contains(&lon)
            {
                this.config.weather.longitude = lon;
                this.config.weather.geocoding_id = None;
                this.schedule_save(cx);
                cx.notify();
            }
        });
        on_change!(self.weather_tz_input, |this, val, cx| {
            let trimmed = val.trim();
            if !trimmed.is_empty() {
                this.config.weather.timezone = trimmed.to_string();
                this.schedule_save(cx);
            }
        });
        on_change!(self.weather_poll_input, |this, val, cx| {
            if let Ok(sec) = val.trim().parse::<u64>() {
                this.config.weather.poll_interval_sec = sec.max(60);
                this.schedule_save(cx);
            }
        });

        on_change!(self.usage_poll_input, |this, val, cx| {
            if let Ok(sec) = val.trim().parse::<u64>() {
                this.config.usage.poll_interval_sec = sec.max(10);
                this.schedule_save(cx);
            }
        });
        on_change!(self.usage_timeout_input, |this, val, cx| {
            if let Ok(sec) = val.trim().parse::<u64>() {
                this.config.usage.timeout_sec = sec.clamp(1, 60);
                this.schedule_save(cx);
            }
        });
        on_change!(self.agy_cmd_input, |this, val, cx| {
            this.config.usage.antigravity.command = parse_command_line(&val);
            this.schedule_save(cx);
        });
        on_change!(self.grok_cmd_input, |this, val, cx| {
            this.config.usage.grokbuild.command = parse_command_line(&val);
            this.schedule_save(cx);
        });

        on_change!(self.tab_label_input, |this, val, cx| {
            if let Some(tab) = this.config.macros.tabs.get_mut(this.selected_tab_idx) {
                tab.label = val;
                this.schedule_save(cx);
                cx.notify();
            }
        });
        on_change!(self.tab_id_input, |this, val, cx| {
            let trimmed = val.trim().to_string();
            if !trimmed.is_empty()
                && let Some(tab) = this.config.macros.tabs.get_mut(this.selected_tab_idx)
            {
                let was_active = this.config.macros.active_tab == tab.id;
                tab.id = trimmed.clone();
                if was_active {
                    this.config.macros.active_tab = trimmed;
                }
                this.schedule_save(cx);
                cx.notify();
            }
        });
        on_change!(self.tab_accent_input, |this, val, cx| {
            if let Some(tab) = this.config.macros.tabs.get_mut(this.selected_tab_idx) {
                tab.accent = val;
                this.schedule_save(cx);
                cx.notify();
            }
        });

        on_change!(self.btn_label_input, |this, val, cx| {
            if let Some(btn) = this.selected_button_mut() {
                btn.label = val;
                this.schedule_save(cx);
                cx.notify();
            }
        });
        on_change!(self.btn_subtitle_input, |this, val, cx| {
            if let Some(btn) = this.selected_button_mut() {
                btn.subtitle = val;
                this.schedule_save(cx);
                cx.notify();
            }
        });
        on_change!(self.btn_accent_input, |this, val, cx| {
            if let Some(btn) = this.selected_button_mut() {
                btn.accent = val;
                this.schedule_save(cx);
                cx.notify();
            }
        });
        on_change!(self.btn_action_value_input, |this, val, cx| {
            if let Some(btn) = this.selected_button_mut() {
                match &mut btn.action {
                    KeyAction::Text { value, .. } => *value = val,
                    KeyAction::Key { key, .. } => *key = val,
                }
                this.schedule_save(cx);
                cx.notify();
            }
        });

        let _ = window;
        self._subscriptions = subs;
    }

    pub fn selected_button_mut(&mut self) -> Option<&mut wisecoco_config::MacroButton> {
        let bi = self.selected_btn_idx?;
        self.config
            .macros
            .tabs
            .get_mut(self.selected_tab_idx)?
            .buttons
            .get_mut(bi)
    }

    pub fn schedule_save(&mut self, cx: &mut Context<Self>) {
        self.save_generation = self.save_generation.wrapping_add(1);
        let save_gen = self.save_generation;
        self.save_status = SaveStatus::Pending;
        cx.notify();

        self._save_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(250))
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.save_generation == save_gen {
                    this.save_now(cx);
                }
            });
        }));
    }

    pub fn save_now(&mut self, cx: &mut Context<Self>) {
        self._save_task = None;
        match save_atomic(&self.config_path, &self.config) {
            Ok(()) => self.save_status = SaveStatus::Saved,
            Err(e) => {
                eprintln!("[wisecoco-settings] save failed: {e:#}");
                self.save_status = SaveStatus::Error(format!("저장 실패: {e}"));
            }
        }
        cx.notify();
    }

    pub fn reload_from_disk(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match load_or_init(&self.config_path, false) {
            Ok(cfg) => {
                self.config = cfg;
                self.selected_tab_idx = self
                    .selected_tab_idx
                    .min(self.config.macros.tabs.len().saturating_sub(1));
                self.selected_btn_idx = self
                    .config
                    .macros
                    .tabs
                    .get(self.selected_tab_idx)
                    .and_then(|t| if t.buttons.is_empty() { None } else { Some(0) });
                self.save_status = SaveStatus::Saved;
                self.sync_all_inputs(window, cx);
                self.reload_backgrounds(cx);
                self.reload_gaksis(cx);
                self.refresh_login_item_status(cx);
            }
            Err(e) => {
                self.save_status = SaveStatus::Error(format!("다시 읽기 실패: {e}"));
            }
        }
        cx.notify();
    }

    pub fn restore_defaults(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match DashboardConfig::default_config() {
            Ok(cfg) => {
                self.config = cfg;
                self.selected_tab_idx = self.config.active_tab_index();
                self.selected_btn_idx = self
                    .config
                    .macros
                    .tabs
                    .get(self.selected_tab_idx)
                    .and_then(|t| if t.buttons.is_empty() { None } else { Some(0) });
                self.sync_all_inputs(window, cx);
                self.reload_backgrounds(cx);
                self.reload_gaksis(cx);
                self.save_now(cx);
            }
            Err(e) => {
                self.save_status = SaveStatus::Error(format!("기본값 복원 실패: {e}"));
                cx.notify();
            }
        }
    }

    pub fn sync_all_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.is_syncing = true;
        let cfg = &self.config;
        let panel_op = cfg.display.panel_opacity.clamp(0.0, 1.0);
        let btn_op = cfg.display.button_opacity.clamp(0.0, 1.0);
        self.panel_opacity_slider
            .update(cx, |s, cx| s.set_value(panel_op, window, cx));
        self.button_opacity_slider
            .update(cx, |s, cx| s.set_value(btn_op, window, cx));
        set_input(&self.font_family_input, &cfg.display.font_family, window, cx);
        set_input(
            &self.font_path_input,
            cfg.display.font_path.as_deref().unwrap_or(""),
            window,
            cx,
        );
        set_input(&self.bg_dir_input, &cfg.background.directory, window, cx);
        set_input(&self.gaksi_dir_input, &cfg.gaksi.directory, window, cx);

        set_input(&self.weather_name_input, &cfg.weather.display_name, window, cx);
        set_input(
            &self.weather_lat_input,
            &format!("{:.5}", cfg.weather.latitude),
            window,
            cx,
        );
        set_input(
            &self.weather_lon_input,
            &format!("{:.5}", cfg.weather.longitude),
            window,
            cx,
        );
        set_input(&self.weather_tz_input, &cfg.weather.timezone, window, cx);
        set_input(
            &self.weather_poll_input,
            &cfg.weather.poll_interval_sec.to_string(),
            window,
            cx,
        );

        set_input(
            &self.usage_poll_input,
            &cfg.usage.poll_interval_sec.to_string(),
            window,
            cx,
        );
        set_input(
            &self.usage_timeout_input,
            &cfg.usage.timeout_sec.to_string(),
            window,
            cx,
        );
        set_input(
            &self.agy_cmd_input,
            &format_command_line(&cfg.usage.antigravity.command),
            window,
            cx,
        );
        set_input(
            &self.grok_cmd_input,
            &format_command_line(&cfg.usage.grokbuild.command),
            window,
            cx,
        );
        self.is_syncing = false;
        self.sync_macro_inputs(window, cx);
    }

    pub fn sync_weather_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.is_syncing = true;
        set_input(
            &self.weather_name_input,
            &self.config.weather.display_name,
            window,
            cx,
        );
        set_input(
            &self.weather_lat_input,
            &format!("{:.5}", self.config.weather.latitude),
            window,
            cx,
        );
        set_input(
            &self.weather_lon_input,
            &format!("{:.5}", self.config.weather.longitude),
            window,
            cx,
        );
        set_input(
            &self.weather_tz_input,
            &self.config.weather.timezone,
            window,
            cx,
        );
        self.is_syncing = false;
    }

    pub fn sync_macro_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.is_syncing = true;
        if let Some(tab) = self.config.macros.tabs.get(self.selected_tab_idx) {
            set_input(&self.tab_label_input, &tab.label, window, cx);
            set_input(&self.tab_id_input, &tab.id, window, cx);
            set_input(&self.tab_accent_input, &tab.accent, window, cx);

            if let Some(btn) = self.selected_btn_idx.and_then(|i| tab.buttons.get(i)) {
                set_input(&self.btn_label_input, &btn.label, window, cx);
                set_input(&self.btn_subtitle_input, &btn.subtitle, window, cx);
                set_input(&self.btn_accent_input, &btn.accent, window, cx);
                let val = match &btn.action {
                    KeyAction::Text { value, .. } => value.as_str(),
                    KeyAction::Key { key, .. } => key.as_str(),
                };
                set_input(&self.btn_action_value_input, val, window, cx);
            } else {
                set_input(&self.btn_label_input, "", window, cx);
                set_input(&self.btn_subtitle_input, "", window, cx);
                set_input(&self.btn_accent_input, "", window, cx);
                set_input(&self.btn_action_value_input, "", window, cx);
            }
        }
        self.is_syncing = false;
    }

    pub fn reload_backgrounds(&mut self, cx: &mut Context<Self>) {
        self.backgrounds = discover_backgrounds(&self.config.background);
        self.bg_thumb_gen = self.bg_thumb_gen.wrapping_add(1);
        let thumb_gen = self.bg_thumb_gen;
        self.thumbnails.clear();
        self.refresh_selected_preview(cx);

        let items: Vec<(String, PathBuf)> = self
            .backgrounds
            .iter()
            .map(|e| (e.filename.clone(), e.path.clone()))
            .collect();

        let executor = cx.background_executor().clone();
        self._thumb_task = Some(cx.spawn(async move |this, cx| {
            for chunk in items.chunks(4) {
                let batch_in: Vec<(String, PathBuf)> = chunk.to_vec();
                let decoded = executor
                    .spawn(async move {
                        batch_in
                            .into_iter()
                            .filter_map(|(name, path)| {
                                decode_grid_thumb(&path).map(|img| (name, img))
                            })
                            .collect::<Vec<_>>()
                    })
                    .await;

                let alive = this.update(cx, |this, cx| {
                    if this.bg_thumb_gen != thumb_gen {
                        return false;
                    }
                    for (name, img) in decoded {
                        this.thumbnails.insert(name, img);
                    }
                    cx.notify();
                    true
                });
                if !matches!(alive, Ok(true)) {
                    break;
                }
            }
        }));
    }

    pub fn refresh_selected_preview(&mut self, cx: &mut Context<Self>) {
        let current = self.config.background.current.clone();
        if let Some((name, _)) = &self.selected_preview
            && name == &current
        {
            return;
        }
        let Some(entry) = self.backgrounds.iter().find(|e| e.filename == current) else {
            self.selected_preview = None;
            return;
        };
        let path = entry.path.clone();
        let target_name = current;
        let executor = cx.background_executor().clone();
        self._preview_task = Some(cx.spawn(async move |this, cx| {
            let decoded = executor
                .spawn(async move { decode_preview_banner(&path) })
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.config.background.current == target_name
                    && let Some(img) = decoded
                {
                    this.selected_preview = Some((target_name, img));
                    cx.notify();
                }
            });
        }));
    }

    pub fn reload_gaksis(&mut self, cx: &mut Context<Self>) {
        self.gaksis = discover_gaksi_characters(&self.config.gaksi);
        cx.notify();
    }

    pub fn run_weather_search(&mut self, cx: &mut Context<Self>) {
        let query = self.weather_search_input.read(cx).value().to_string();
        if query.trim().is_empty() {
            return;
        }
        self.weather_searching = true;
        self.weather_search_error = None;
        cx.notify();

        let executor = cx.background_executor().clone();
        self._weather_search_task = Some(cx.spawn(async move |this, cx| {
            let res = executor
                .spawn(async move { search_open_meteo_locations(&query) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.weather_searching = false;
                match res {
                    Ok(results) => {
                        this.weather_results = results;
                        if this.weather_results.is_empty() {
                            this.weather_search_error = Some(
                                "검색 결과가 없습니다. 시/군/구 이름(예: 광주시, Seongnam, Busan)으로 검색해 보세요."
                                    .to_string(),
                            );
                        }
                    }
                    Err(e) => {
                        this.weather_results.clear();
                        this.weather_search_error = Some(format!("검색 실패: {e}"));
                    }
                }
                cx.notify();
            });
        }));
    }

    pub fn test_usage_command(&mut self, target: UsageTarget, cx: &mut Context<Self>) {
        let args = match target {
            UsageTarget::Antigravity => self.config.usage.antigravity.command.clone(),
            UsageTarget::GrokBuild => self.config.usage.grokbuild.command.clone(),
        };
        let timeout_sec = self.config.usage.timeout_sec.clamp(1, 30);
        match target {
            UsageTarget::Antigravity => self.agy_test = UsageTestState::Running,
            UsageTarget::GrokBuild => self.grok_test = UsageTestState::Running,
        }
        cx.notify();

        let executor = cx.background_executor().clone();
        let task = cx.spawn(async move |this, cx| {
            let outcome = executor
                .spawn(async move { run_command_preview(&args, timeout_sec) })
                .await;
            let _ = this.update(cx, |this, cx| {
                let state = match outcome {
                    Ok(s) => UsageTestState::Ok(s),
                    Err(e) => UsageTestState::Err(e),
                };
                match target {
                    UsageTarget::Antigravity => this.agy_test = state,
                    UsageTarget::GrokBuild => this.grok_test = state,
                }
                cx.notify();
            });
        });
        match target {
            UsageTarget::Antigravity => self._agy_test_task = Some(task),
            UsageTarget::GrokBuild => self._grok_test_task = Some(task),
        }
    }

    pub fn open_yaml_external(&self) {
        let _ = Command::new("/usr/bin/open")
            .arg(&self.config_path)
            .spawn();
    }

    pub fn refresh_login_item_status(&mut self, cx: &mut Context<Self>) {
        let executor = cx.background_executor().clone();
        self._login_item_task = Some(cx.spawn(async move |this, cx| {
            let outcome = executor.spawn(async move { login_item::query_status() }).await;
            let _ = this.update(cx, |this, cx| {
                match outcome {
                    Ok(state) => {
                        this.login_item_state = state;
                        this.login_item_error = None;
                    }
                    Err(err) => {
                        this.login_item_state = LoginItemState::Unavailable;
                        this.login_item_error = Some(err);
                    }
                }
                cx.notify();
            });
        }));
    }

    pub fn set_login_item_enabled(&mut self, enabled: bool, cx: &mut Context<Self>) {
        if self.login_item_busy {
            return;
        }
        self.login_item_busy = true;
        self.login_item_error = None;
        cx.notify();

        let executor = cx.background_executor().clone();
        self._login_item_task = Some(cx.spawn(async move |this, cx| {
            let outcome = executor
                .spawn(async move { login_item::set_enabled(enabled) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.login_item_busy = false;
                match outcome {
                    Ok(state) => {
                        this.login_item_state = state;
                        this.login_item_error = None;
                    }
                    Err(err) => {
                        this.login_item_error = Some(err);
                    }
                }
                cx.notify();
            });
        }));
    }

    pub fn open_login_items_settings(&self) {
        login_item::open_login_items_settings();
    }

    fn confirm_restore_defaults(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let view = cx.entity().clone();
        window.open_alert_dialog(cx, move |alert, _, _| {
            let view = view.clone();
            alert
                .title("기본값 복원")
                .description(
                    "현재 설정(배경, 각시, 날씨 지역, 사용량 명령어, 매크로 버튼)을 기본값으로 덮어씁니다. 계속할까요?",
                )
                .show_cancel(true)
                .ok_text("복원")
                .cancel_text("취소")
                .on_ok(move |_, window, cx| {
                    view.update(cx, |this, cx| {
                        this.restore_defaults(window, cx);
                    });
                    true
                })
        });
    }

    fn render_save_badge(&self, cx: &App) -> impl IntoElement {
        match &self.save_status {
            SaveStatus::Saved => div()
                .flex()
                .items_center()
                .gap_1()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(Icon::new(IconName::CircleCheck).xsmall().text_color(rgb(0x3DD68C)))
                .child("자동 저장됨"),
            SaveStatus::Pending => div()
                .flex()
                .items_center()
                .gap_1()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child("저장 중..."),
            SaveStatus::Error(msg) => div()
                .flex()
                .items_center()
                .gap_1()
                .text_xs()
                .text_color(cx.theme().danger)
                .child(Icon::new(IconName::CircleAlert).xsmall())
                .child(msg.clone()),
        }
    }

    fn render_title_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let path_display = self.config_path.display().to_string();
        TitleBar::new().child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .w_full()
                .pr_3()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .child(
                            div()
                                .text_sm()
                                .font_semibold()
                                .text_color(cx.theme().foreground)
                                .child("WisecocoBar 설정"),
                        )
                        .child(self.render_save_badge(cx)),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1p5()
                        .child(
                            Button::new("reload-cfg")
                                .ghost()
                                .xsmall()
                                .icon(IconName::RefreshCw)
                                .label("새로고침")
                                .tooltip("디스크에서 dashboard.yaml 다시 불러오기 (⌘R)")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.reload_from_disk(window, cx);
                                })),
                        )
                        .child(
                            Button::new("open-yaml")
                                .outline()
                                .xsmall()
                                .icon(IconName::ExternalLink)
                                .label("YAML 열기")
                                .tooltip(format!("직접 편집: {path_display}"))
                                .on_click(cx.listener(|this, _, _, _| {
                                    this.open_yaml_external();
                                })),
                        )
                        .child(
                            Button::new("reset-defaults")
                                .ghost()
                                .xsmall()
                                .icon(IconName::Undo2)
                                .label("기본값 복원")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.confirm_restore_defaults(window, cx);
                                })),
                        ),
                ),
        )
    }

    fn render_sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let sidebar_bg = theme.sidebar;
        let border_col = theme.border;
        let muted_fg = theme.muted_foreground;
        let fg = theme.foreground;
        let active_bg = theme.sidebar_accent;
        let primary = theme.primary;

        let short_path = abbreviate_home(&self.config_path);

        div()
            .w(px(216.0))
            .flex_shrink_0()
            .h_full()
            .bg(sidebar_bg)
            .border_r_1()
            .border_color(border_col)
            .flex()
            .flex_col()
            .justify_between()
            .p_3()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .children(SettingsPageId::ALL.into_iter().map(|page| {
                        let is_active = self.active_page == page;
                        div()
                            .id(("nav", page as usize))
                            .flex()
                            .items_center()
                            .gap_2p5()
                            .px_3()
                            .py_2()
                            .rounded_md()
                            .cursor_pointer()
                            .text_sm()
                            .when(is_active, |d| {
                                d.bg(active_bg).font_semibold().text_color(fg)
                            })
                            .when(!is_active, |d| {
                                d.text_color(muted_fg)
                                    .hover(|s| s.bg(active_bg.opacity(0.55)).text_color(fg))
                            })
                            .child(
                                Icon::new(page.icon())
                                    .small()
                                    .text_color(if is_active { primary } else { muted_fg }),
                            )
                            .child(page.label())
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.active_page = page;
                                cx.notify();
                            }))
                    })),
            )
            .child(
                div()
                    .pt_3()
                    .border_t_1()
                    .border_color(border_col)
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .text_xs()
                            .text_color(muted_fg)
                            .child("변경 후 1초 내 대시보드 자동 반영"),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(muted_fg.opacity(0.8))
                            .truncate()
                            .child(short_path),
                    )
                    .child(
                        div()
                            .pt_1()
                            .text_xs()
                            .text_color(muted_fg)
                            .child(format!("버전 {}", env!("WISECOCO_GIT_VERSION"))),
                    ),
            )
    }
}

impl Render for SettingsApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let content = match self.active_page {
            SettingsPageId::DisplayAndBackground => pages::display_bg::render(self, cx).into_any_element(),
            SettingsPageId::Gaksi => pages::gaksi::render(self, cx).into_any_element(),
            SettingsPageId::Weather => pages::weather::render(self, cx).into_any_element(),
            SettingsPageId::Usage => pages::usage::render(self, cx).into_any_element(),
            SettingsPageId::Macros => pages::macros::render(self, cx).into_any_element(),
        };

        let _ = window;

        div()
            .id("wisecoco-settings-root")
            .size_full()
            .flex()
            .flex_col()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .on_action(cx.listener(|this, _: &SaveNow, _, cx| {
                this.save_now(cx);
            }))
            .on_action(cx.listener(|this, _: &ReloadConfig, window, cx| {
                this.reload_from_disk(window, cx);
            }))
            .on_action(cx.listener(|this, _: &CloseWindow, window, cx| {
                if matches!(this.save_status, SaveStatus::Pending) {
                    this.save_now(cx);
                }
                window.remove_window();
            }))
            .child(self.render_title_bar(cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .child(self.render_sidebar(cx))
                    .child(
                        div()
                            .id("settings-content-scroll")
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .overflow_y_scrollbar()
                            .p_6()
                            .child(content),
                    ),
            )
    }
}

pub fn set_input(input: &Entity<InputState>, value: &str, window: &mut Window, cx: &mut App) {
    let cur = input.read(cx).value();
    if cur.as_ref() != value {
        let v = value.to_string();
        input.update(cx, |s, cx| s.set_value(v, window, cx));
    }
}

pub fn hex_color_u32(hex: &str) -> gpui_kit::Rgba {
    let [r, g, b] = wisecoco_config::parse_hex_rgb(hex);
    rgb((u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b))
}

pub fn abbreviate_home(path: &std::path::Path) -> String {
    let s = path.display().to_string();
    if let Some(home) = std::env::var_os("HOME") {
        let home_s = home.to_string_lossy();
        if let Some(rest) = s.strip_prefix(home_s.as_ref()) {
            return format!("~{rest}");
        }
    }
    s
}

fn run_command_preview(args: &[String], timeout_sec: u64) -> Result<String, String> {
    let Some((prog, rest)) = args.split_first() else {
        return Err("명령어가 비어 있습니다.".to_string());
    };
    let bin = wisecoco_config::resolve_command_binary(prog);
    let mut child = Command::new(&bin)
        .args(rest)
        .env("PATH", wisecoco_config::augmented_path())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("실행 실패 ({bin}): {e}"))?;

    let deadline = Instant::now() + Duration::from_secs(timeout_sec);
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(format!("시간 초과 ({timeout_sec}초)"));
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(e) => return Err(format!("대기 오류: {e}")),
        }
    }

    let out = child
        .wait_with_output()
        .map_err(|e| format!("출력 읽기 오류: {e}"))?;
    let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
    if out.status.success() {
        let preview = if stdout.is_empty() {
            "(성공, 출력 없음)".to_string()
        } else {
            truncate_lines(&stdout, 6, 360)
        };
        Ok(preview)
    } else {
        let detail = if !stderr.is_empty() { stderr } else { stdout };
        Err(format!(
            "종료 코드 {}: {}",
            out.status,
            truncate_lines(&detail, 3, 240)
        ))
    }
}

fn truncate_lines(text: &str, max_lines: usize, max_chars: usize) -> String {
    let joined = text.lines().take(max_lines).collect::<Vec<_>>().join("\n");
    if joined.chars().count() > max_chars {
        let mut s: String = joined.chars().take(max_chars).collect();
        s.push('…');
        s
    } else if text.lines().count() > max_lines {
        format!("{joined}\n…")
    } else {
        joined
    }
}
