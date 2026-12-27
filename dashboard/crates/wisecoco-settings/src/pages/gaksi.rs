use std::fs;
use std::path::Path;

use gpui_kit::component::button::Button;
use gpui_kit::component::input::Input;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme, Icon, IconName, Sizable, StyledExt};
use gpui_kit::{
    Context, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled,
    div, prelude::FluentBuilder, px,
};

use crate::app::SettingsApp;
use crate::pages::{page_header, section_card, setting_row};

pub fn render(app: &SettingsApp, cx: &mut Context<SettingsApp>) -> impl IntoElement {
    let theme = cx.theme();
    let border_col = theme.border;
    let muted_bg = theme.muted;
    let muted_fg = theme.muted_foreground;
    let fg = theme.foreground;
    let primary = theme.primary;
    let primary_fg = theme.primary_foreground;
    let current = app.config.gaksi.current.clone();

    div()
        .flex()
        .flex_col()
        .gap_5()
        .max_w(px(820.0))
        .child(page_header(
            "각시 캐릭터",
            "대시보드 3열에 표시되는 라이브 Gaksi 아바타를 선택합니다.",
            cx,
        ))
        .child(
            section_card("캐릭터 선택", cx)
                .when(app.gaksis.is_empty(), |d| {
                    d.child(
                        div()
                            .p_4()
                            .rounded_md()
                            .bg(muted_bg.opacity(0.4))
                            .text_sm()
                            .text_color(muted_fg)
                            .child("발견된 .gaksi 또는 .zip 캐릭터 파일이 없습니다."),
                    )
                })
                .child(
                    div()
                        .grid()
                        .grid_cols(3)
                        .gap_3()
                        .children(app.gaksis.iter().enumerate().map(|(ix, entry)| {
                            let is_selected = entry.filename == current;
                            let filename = entry.filename.clone();
                            let stem = Path::new(&entry.filename)
                                .file_stem()
                                .and_then(|s| s.to_str())
                                .unwrap_or(&entry.filename);
                            let display_name = display_gaksi_name(stem);
                            let size_mb = fs::metadata(&entry.path)
                                .map(|m| m.len() as f64 / (1024.0 * 1024.0))
                                .unwrap_or(0.0);

                            div()
                                .id(("gaksi-card", ix))
                                .flex()
                                .flex_col()
                                .gap_3()
                                .p_4()
                                .rounded_lg()
                                .cursor_pointer()
                                .border_2()
                                .when(is_selected, |d| {
                                    d.border_color(primary).bg(primary.opacity(0.09))
                                })
                                .when(!is_selected, |d| {
                                    d.border_color(border_col)
                                        .bg(muted_bg.opacity(0.25))
                                        .hover(|s| s.border_color(primary.opacity(0.5)))
                                })
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .child(
                                            div()
                                                .w(px(40.0))
                                                .h(px(40.0))
                                                .rounded_full()
                                                .bg(if is_selected {
                                                    primary
                                                } else {
                                                    muted_bg
                                                })
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .child(
                                                    Icon::new(IconName::Bot).text_color(
                                                        if is_selected {
                                                            primary_fg
                                                        } else {
                                                            muted_fg
                                                        },
                                                    ),
                                                ),
                                        )
                                        .when(is_selected, |d| {
                                            d.child(
                                                div()
                                                    .flex()
                                                    .items_center()
                                                    .gap_1()
                                                    .px_2()
                                                    .py_0p5()
                                                    .rounded_sm()
                                                    .bg(primary.opacity(0.18))
                                                    .text_xs()
                                                    .font_medium()
                                                    .text_color(primary)
                                                    .child(Icon::new(IconName::Check).xsmall())
                                                    .child("선택됨"),
                                            )
                                        }),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap_0p5()
                                        .child(
                                            div()
                                                .text_base()
                                                .font_semibold()
                                                .text_color(fg)
                                                .child(display_name),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(muted_fg)
                                                .child(format!(
                                                    "{} · {:.1} MB",
                                                    entry.filename, size_mb
                                                )),
                                        ),
                                )
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if this.config.gaksi.current != filename {
                                        this.config.gaksi.current = filename.clone();
                                        this.schedule_save(cx);
                                        cx.notify();
                                    }
                                }))
                        })),
                ),
        )
        .child(
            section_card("캐릭터 경로 및 옵션", cx)
                .child(setting_row(
                    "캐릭터 디렉토리",
                    "기본 번들 경로: assets/gaksi",
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .w(px(340.0))
                        .child(div().flex_1().child(Input::new(&app.gaksi_dir_input)))
                        .child(
                            Button::new("gaksi-reload")
                                .outline()
                                .small()
                                .icon(IconName::RefreshCw)
                                .label("다시 읽기")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.reload_gaksis(cx);
                                })),
                        ),
                    cx,
                ))
                .child(setting_row(
                    "투명 배경 사용",
                    "배경 명화 위에 캐릭터를 투명 합성합니다.",
                    Switch::new("gaksi-transparent")
                        .checked(app.config.gaksi.transparent_background)
                        .on_change(cx.listener(|this, checked, _, cx| {
                            this.config.gaksi.transparent_background = *checked;
                            this.schedule_save(cx);
                            cx.notify();
                        })),
                    cx,
                )),
        )
}

fn display_gaksi_name(stem: &str) -> String {
    match stem.to_ascii_lowercase().as_str() {
        "sull" => "Sull (설)".to_string(),
        "ka" => "Ka (가)".to_string(),
        "jang" => "Jang (장)".to_string(),
        _ => stem.to_string(),
    }
}
