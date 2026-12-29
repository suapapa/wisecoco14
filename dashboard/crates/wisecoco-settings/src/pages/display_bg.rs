use gpui_kit::component::button::Button;
use gpui_kit::component::input::Input;
use gpui_kit::component::slider::Slider;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme, Disableable, Icon, IconName, Sizable, StyledExt};
use gpui_kit::{
    Context, InteractiveElement, IntoElement, ObjectFit, ParentElement, StatefulInteractiveElement,
    Styled, StyledImage, div, img, prelude::FluentBuilder, px,
};

use crate::app::SettingsApp;
use crate::login_item::LoginItemState;
use crate::pages::{page_header, section_card, setting_row};

pub fn render(app: &SettingsApp, cx: &mut Context<SettingsApp>) -> impl IntoElement {
    let theme = cx.theme();
    let border_col = theme.border;
    let muted_bg = theme.muted;
    let muted_fg = theme.muted_foreground;
    let fg = theme.foreground;
    let primary = theme.primary;
    let primary_fg = theme.primary_foreground;

    let panel_pct = (app.config.display.panel_opacity.clamp(0.0, 1.0) * 100.0).round() as u32;
    let btn_pct = (app.config.display.button_opacity.clamp(0.0, 1.0) * 100.0).round() as u32;

    let selected_bg_name = app.config.background.current.clone();
    let selected_art = app
        .backgrounds
        .iter()
        .find(|e| e.filename == selected_bg_name);

    let filter = app
        .bg_filter_input
        .read(cx)
        .value()
        .to_string()
        .to_lowercase();

    let filtered_bgs: Vec<_> = app
        .backgrounds
        .iter()
        .filter(|entry| {
            if filter.is_empty() {
                return true;
            }
            entry.title_ko.to_lowercase().contains(&filter)
                || entry.artist_ko.to_lowercase().contains(&filter)
                || entry.filename.to_lowercase().contains(&filter)
        })
        .cloned()
        .collect();

    let login_state = app.login_item_state;
    let login_desc = match login_state {
        LoginItemState::Loading => "로그인 항목 상태를 확인하는 중...",
        LoginItemState::Enabled => "Mac 부팅 및 로그인 시 WisecocoBar를 자동으로 실행합니다.",
        LoginItemState::NotRegistered => "Mac 부팅 및 로그인 시 WisecocoBar를 자동으로 실행합니다.",
        LoginItemState::RequiresApproval => {
            "시스템 설정 > 일반 > 로그인 항목에서 WisecocoBar를 허용해 주세요."
        }
        LoginItemState::Unavailable => {
            "WisecocoBar.app 번들로 실행할 때만 사용할 수 있습니다."
        }
    };
    let show_login_action =
        login_state == LoginItemState::RequiresApproval || app.login_item_error.is_some();

    div()
        .flex()
        .flex_col()
        .gap_5()
        .max_w(px(860.0))
        .child(page_header(
            "화면 · 배경",
            "패널 투명도, 폰트, 3840×1100 명화 배경을 설정합니다.",
            cx,
        ))
        .child(
            section_card("앱 실행", cx)
                .child(setting_row(
                    "로그인 시 자동 실행",
                    login_desc,
                    Switch::new("launch-at-login")
                        .checked(matches!(login_state, LoginItemState::Enabled))
                        .disabled(
                            app.login_item_busy
                                || matches!(
                                    login_state,
                                    LoginItemState::Loading | LoginItemState::Unavailable
                                ),
                        )
                        .on_change(cx.listener(|this, checked, _, cx| {
                            this.set_login_item_enabled(*checked, cx);
                        })),
                    cx,
                ))
                .when(show_login_action, |d| {
                    let helper_text = app
                        .login_item_error
                        .clone()
                        .unwrap_or_else(|| {
                            "시스템 설정 > 일반 > 로그인 항목에서 승인이 필요합니다.".to_string()
                        });
                    let is_err = app.login_item_error.is_some();
                    d.child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_3()
                            .px_3()
                            .py_2()
                            .rounded_md()
                            .bg(muted_bg.opacity(0.45))
                            .border_1()
                            .border_color(border_col)
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(if is_err { cx.theme().danger } else { muted_fg })
                                    .child(helper_text),
                            )
                            .child(
                                Button::new("open-login-items")
                                    .outline()
                                    .small()
                                    .icon(IconName::ExternalLink)
                                    .label("로그인 항목 열기")
                                    .on_click(cx.listener(|this, _, _, _| {
                                        this.open_login_items_settings();
                                    })),
                            ),
                    )
                }),
        )
        .child(
            section_card("글래스 투명도 & 폰트", cx)
                .child(setting_row(
                    "패널 불투명도",
                    "시계, 날씨, 시스템, 사용량 패널의 유리 배경 진하기",
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .w(px(280.0))
                        .child(div().flex_1().child(Slider::new(&app.panel_opacity_slider)))
                        .child(
                            div()
                                .w(px(44.0))
                                .text_right()
                                .text_sm()
                                .font_medium()
                                .text_color(fg)
                                .child(format!("{panel_pct}%")),
                        ),
                    cx,
                ))
                .child(setting_row(
                    "버튼 불투명도",
                    "매크로 패드 버튼 표면의 진하기",
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .w(px(280.0))
                        .child(div().flex_1().child(Slider::new(&app.button_opacity_slider)))
                        .child(
                            div()
                                .w(px(44.0))
                                .text_right()
                                .text_sm()
                                .font_medium()
                                .text_color(fg)
                                .child(format!("{btn_pct}%")),
                        ),
                    cx,
                ))
                .child(setting_row(
                    "폰트 패밀리",
                    "기본 권장 폰트: D2Coding",
                    div().w(px(280.0)).child(Input::new(&app.font_family_input)),
                    cx,
                ))
                .child(setting_row(
                    "커스텀 폰트 경로",
                    "TTF/OTF/TTC 파일 경로를 직접 지정할 수 있습니다.",
                    div().w(px(280.0)).child(Input::new(&app.font_path_input)),
                    cx,
                ))
                .child(setting_row(
                    "상단 리본 표시",
                    "비활성화 시 풀스크린 4열 대시보드 레이아웃을 사용합니다.",
                    Switch::new("show-top-ribbon")
                        .checked(app.config.display.show_top_ribbon)
                        .on_change(cx.listener(|this, checked, _, cx| {
                            this.config.display.show_top_ribbon = *checked;
                            this.schedule_save(cx);
                            cx.notify();
                        })),
                    cx,
                )),
        )
        .child(
            section_card("배경 명화 선택", cx)
                // Selected hero banner
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .p_3()
                        .rounded_md()
                        .bg(muted_bg.opacity(0.45))
                        .border_1()
                        .border_color(border_col)
                        .child(
                            div()
                                .w_full()
                                .h(px(176.0))
                                .rounded_md()
                                .overflow_hidden()
                                .bg(muted_bg)
                                .flex()
                                .items_center()
                                .justify_center()
                                .map(|d| {
                                    if let Some((name, preview)) = &app.selected_preview
                                        && name == &selected_bg_name
                                    {
                                        d.child(
                                            img(preview.clone())
                                                .w_full()
                                                .h_full()
                                                .object_fit(ObjectFit::Cover),
                                        )
                                    } else {
                                        d.child(
                                            div()
                                                .text_xs()
                                                .text_color(muted_fg)
                                                .child("미리보기 불러오는 중..."),
                                        )
                                    }
                                }),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap_3()
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap_0p5()
                                        .child(
                                            div()
                                                .text_sm()
                                                .font_semibold()
                                                .text_color(fg)
                                                .child(
                                                    selected_art
                                                        .map(|a| a.title_ko.clone())
                                                        .unwrap_or_else(|| {
                                                            selected_bg_name.clone()
                                                        }),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(muted_fg)
                                                .child(match selected_art {
                                                    Some(a) if !a.artist_ko.is_empty() => {
                                                        if a.year.is_empty() {
                                                            format!(
                                                                "{} · {}",
                                                                a.artist_ko, a.filename
                                                            )
                                                        } else {
                                                            format!(
                                                                "{} ({}) · {}",
                                                                a.artist_ko, a.year, a.filename
                                                            )
                                                        }
                                                    }
                                                    _ => selected_bg_name.clone(),
                                                }),
                                        ),
                                )
                                .child(
                                    div()
                                        .px_2()
                                        .py_0p5()
                                        .rounded_sm()
                                        .bg(primary.opacity(0.16))
                                        .text_xs()
                                        .font_medium()
                                        .text_color(primary)
                                        .child("현재 적용됨"),
                                ),
                        ),
                )
                // Directory + refresh + filter controls
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .flex_1()
                                .child(Input::new(&app.bg_dir_input)),
                        )
                        .child(
                            Button::new("bg-reload")
                                .outline()
                                .small()
                                .icon(IconName::RefreshCw)
                                .label("목록 다시 읽기")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.reload_backgrounds(cx);
                                })),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .flex_1()
                                .child(
                                    Input::new(&app.bg_filter_input).prefix(IconName::Search),
                                ),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(muted_fg)
                                .child(format!("{}개", filtered_bgs.len())),
                        ),
                )
                // 3-column wallpaper grid
                .child(
                    div()
                        .grid()
                        .grid_cols(3)
                        .gap_3()
                        .children(filtered_bgs.into_iter().enumerate().map(|(ix, entry)| {
                            let is_selected = entry.filename == selected_bg_name;
                            let thumb = app.thumbnails.get(&entry.filename).cloned();
                            let filename = entry.filename.clone();
                            let subtitle = if !entry.artist_ko.is_empty() {
                                entry.artist_ko.clone()
                            } else {
                                entry.filename.clone()
                            };

                            div()
                                .id(("bg-card", ix))
                                .relative()
                                .flex()
                                .flex_col()
                                .gap_1p5()
                                .p_2()
                                .rounded_md()
                                .cursor_pointer()
                                .border_2()
                                .when(is_selected, |d| {
                                    d.border_color(primary).bg(primary.opacity(0.08))
                                })
                                .when(!is_selected, |d| {
                                    d.border_color(border_col)
                                        .bg(muted_bg.opacity(0.25))
                                        .hover(|s| s.border_color(primary.opacity(0.55)))
                                })
                                .child(
                                    div()
                                        .relative()
                                        .w_full()
                                        .h(px(72.0))
                                        .rounded_sm()
                                        .overflow_hidden()
                                        .bg(muted_bg)
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .map(|d| match thumb {
                                            Some(img_arc) => d.child(
                                                img(img_arc)
                                                    .w_full()
                                                    .h_full()
                                                    .object_fit(ObjectFit::Cover),
                                            ),
                                            None => d.child(
                                                div()
                                                    .text_xs()
                                                    .text_color(muted_fg)
                                                    .child("로딩..."),
                                            ),
                                        })
                                        .when(is_selected, |d| {
                                            d.child(
                                                div()
                                                    .absolute()
                                                    .top_1()
                                                    .right_1()
                                                    .w(px(20.0))
                                                    .h(px(20.0))
                                                    .rounded_full()
                                                    .bg(primary)
                                                    .flex()
                                                    .items_center()
                                                    .justify_center()
                                                    .child(
                                                        Icon::new(IconName::Check)
                                                            .xsmall()
                                                            .text_color(primary_fg),
                                                    ),
                                            )
                                        }),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .font_semibold()
                                        .text_color(fg)
                                        .truncate()
                                        .child(entry.title_ko),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(muted_fg)
                                        .truncate()
                                        .child(subtitle),
                                )
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if this.config.background.current != filename {
                                        this.config.background.current = filename.clone();
                                        this.refresh_selected_preview(cx);
                                        this.schedule_save(cx);
                                        cx.notify();
                                    }
                                }))
                        })),
                ),
        )
}
