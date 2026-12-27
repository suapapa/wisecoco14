use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::input::Input;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme, Icon, IconName, Sizable, StyledExt};
use gpui_kit::{
    Context, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled,
    div, prelude::FluentBuilder, px,
};
use wisecoco_config::KOREA_WEATHER_PRESETS;

use crate::app::SettingsApp;
use crate::pages::{page_header, section_card, setting_row};

pub fn render(app: &SettingsApp, cx: &mut Context<SettingsApp>) -> impl IntoElement {
    let theme = cx.theme();
    let border_col = theme.border;
    let muted_bg = theme.muted;
    let muted_fg = theme.muted_foreground;
    let fg = theme.foreground;
    let primary = theme.primary;
    let danger = theme.danger;

    let cur_lat = app.config.weather.latitude;
    let cur_lon = app.config.weather.longitude;

    div()
        .flex()
        .flex_col()
        .gap_5()
        .max_w(px(820.0))
        .child(page_header(
            "날씨 · 미세먼지",
            "Open-Meteo 기반 지역 좌표와 미세먼지(PM10/PM2.5) 표시를 설정합니다.",
            cx,
        ))
        .child(
            section_card("지역 빠른 검색 (Open-Meteo Geocoding)", cx)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .flex_1()
                                .child(
                                    Input::new(&app.weather_search_input).prefix(IconName::Search),
                                ),
                        )
                        .child(
                            Button::new("weather-search-btn")
                                .primary()
                                .small()
                                .loading(app.weather_searching)
                                .label("검색")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.run_weather_search(cx);
                                })),
                        ),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(muted_fg)
                        .child("팁: \"경기도 광주시\" 대신 시/군/구 이름(\"광주시\", \"Seongnam\", \"Busan\")으로 검색하세요."),
                )
                .when_some(app.weather_search_error.clone(), |d, err| {
                    d.child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1p5()
                            .text_xs()
                            .text_color(danger)
                            .child(Icon::new(IconName::CircleAlert).xsmall())
                            .child(err),
                    )
                })
                .when(!app.weather_results.is_empty(), |d| {
                    d.child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1p5()
                            .max_h(px(220.0))
                            .children(app.weather_results.iter().enumerate().map(|(ix, r)| {
                                let label = r.display_label();
                                let detail = format!(
                                    "{} · {:.4}, {:.4} · {}",
                                    r.country_code, r.latitude, r.longitude, r.timezone
                                );
                                let picked = r.clone();
                                div()
                                    .id(("geo-res", ix))
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .px_3()
                                    .py_2()
                                    .rounded_md()
                                    .border_1()
                                    .border_color(border_col)
                                    .bg(muted_bg.opacity(0.25))
                                    .cursor_pointer()
                                    .hover(|s| s.border_color(primary).bg(primary.opacity(0.08)))
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .gap_0p5()
                                            .child(
                                                div()
                                                    .text_sm()
                                                    .font_medium()
                                                    .text_color(fg)
                                                    .child(label),
                                            )
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .text_color(muted_fg)
                                                    .child(detail),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_medium()
                                            .text_color(primary)
                                            .child("적용"),
                                    )
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.config.weather.display_name = picked.display_label();
                                        this.config.weather.latitude = picked.latitude;
                                        this.config.weather.longitude = picked.longitude;
                                        this.config.weather.timezone = picked.timezone.clone();
                                        this.config.weather.geocoding_id =
                                            if picked.id > 0 { Some(picked.id) } else { None };
                                        this.sync_weather_inputs(window, cx);
                                        this.schedule_save(cx);
                                        cx.notify();
                                    }))
                            })),
                    )
                })
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .pt_2()
                        .border_t_1()
                        .border_color(border_col)
                        .child(
                            div()
                                .text_xs()
                                .font_medium()
                                .text_color(muted_fg)
                                .child("한국 주요 지역 프리셋"),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .gap_2()
                                .children(KOREA_WEATHER_PRESETS.iter().enumerate().map(
                                    |(ix, preset)| {
                                        let is_active = app.config.weather.geocoding_id
                                            == Some(preset.geocoding_id)
                                            || ((cur_lat - preset.latitude).abs() < 0.002
                                                && (cur_lon - preset.longitude).abs() < 0.002);
                                        let p = *preset;
                                        Button::new(("preset", ix))
                                            .small()
                                            .map(|b| {
                                                if is_active {
                                                    b.primary()
                                                } else {
                                                    b.outline()
                                                }
                                            })
                                            .label(p.display_name)
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                this.config.weather.display_name =
                                                    p.display_name.to_string();
                                                this.config.weather.latitude = p.latitude;
                                                this.config.weather.longitude = p.longitude;
                                                this.config.weather.timezone =
                                                    p.timezone.to_string();
                                                this.config.weather.geocoding_id =
                                                    Some(p.geocoding_id);
                                                this.sync_weather_inputs(window, cx);
                                                this.schedule_save(cx);
                                                cx.notify();
                                            }))
                                    },
                                )),
                        ),
                ),
        )
        .child(
            section_card("상세 위치 및 갱신 설정", cx)
                .child(setting_row(
                    "표시 이름",
                    "대시보드 날씨 카드에 표시되는 지역 이름",
                    div().w(px(260.0)).child(Input::new(&app.weather_name_input)),
                    cx,
                ))
                .child(setting_row(
                    "위도 (Latitude)",
                    "북위(+), 범위 -90.0 ~ 90.0",
                    div().w(px(260.0)).child(Input::new(&app.weather_lat_input)),
                    cx,
                ))
                .child(setting_row(
                    "경도 (Longitude)",
                    "동경(+), 범위 -180.0 ~ 180.0",
                    div().w(px(260.0)).child(Input::new(&app.weather_lon_input)),
                    cx,
                ))
                .child(setting_row(
                    "타임존 (IANA)",
                    "한국 기본값: Asia/Seoul",
                    div().w(px(260.0)).child(Input::new(&app.weather_tz_input)),
                    cx,
                ))
                .child(setting_row(
                    "갱신 주기 (초)",
                    "최소 60초, 기본값 600초 (10분)",
                    div().w(px(260.0)).child(Input::new(&app.weather_poll_input)),
                    cx,
                ))
                .child(setting_row(
                    "미세먼지(PM10/PM2.5) 표시",
                    "Open-Meteo 대기질 API를 함께 조회합니다.",
                    Switch::new("weather-air-quality")
                        .checked(app.config.weather.air_quality)
                        .on_change(cx.listener(|this, checked, _, cx| {
                            this.config.weather.air_quality = *checked;
                            this.schedule_save(cx);
                            cx.notify();
                        })),
                    cx,
                )),
        )
}
