use gpui_kit::component::button::Button;
use gpui_kit::component::input::Input;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme, Icon, IconName, Sizable, StyledExt};
use gpui_kit::{Context, IntoElement, ParentElement, Styled, div, px, rgb};

use crate::app::{SettingsApp, UsageTarget, UsageTestState};
use crate::pages::{page_header, section_card, setting_row};

pub fn render(app: &SettingsApp, cx: &mut Context<SettingsApp>) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap_5()
        .max_w(px(820.0))
        .child(page_header(
            "AI 사용량",
            "Antigravity(agy) 및 GrokBuild(grok) 사용량 조회 명령어와 주기를 설정합니다.",
            cx,
        ))
        .child(
            section_card("공통 폴링 설정", cx)
                .child(setting_row(
                    "갱신 주기 (초)",
                    "최소 10초, 기본값 60초",
                    div().w(px(200.0)).child(Input::new(&app.usage_poll_input)),
                    cx,
                ))
                .child(setting_row(
                    "명령어 타임아웃 (초)",
                    "CLI 응답 대기 제한 시간 (1~60초)",
                    div().w(px(200.0)).child(Input::new(&app.usage_timeout_input)),
                    cx,
                )),
        )
        .child(render_provider_card(
            "Antigravity (agy usage)",
            "agy-enabled",
            "agy-test-btn",
            app.config.usage.antigravity.enabled,
            &app.agy_cmd_input,
            &app.agy_fallback_input,
            &app.agy_test,
            UsageTarget::Antigravity,
            cx,
        ))
        .child(render_provider_card(
            "GrokBuild (grok usage)",
            "grok-enabled",
            "grok-test-btn",
            app.config.usage.grokbuild.enabled,
            &app.grok_cmd_input,
            &app.grok_fallback_input,
            &app.grok_test,
            UsageTarget::GrokBuild,
            cx,
        ))
}

#[allow(clippy::too_many_arguments)]
fn render_provider_card(
    title: &'static str,
    switch_id: &'static str,
    test_btn_id: &'static str,
    enabled: bool,
    cmd_input: &gpui_kit::Entity<gpui_kit::component::input::InputState>,
    fallback_input: &gpui_kit::Entity<gpui_kit::component::input::InputState>,
    test_state: &UsageTestState,
    target: UsageTarget,
    cx: &mut Context<SettingsApp>,
) -> impl IntoElement {
    let running = matches!(test_state, UsageTestState::Running);
    let theme = cx.theme();
    let muted_bg = theme.muted;
    let border_col = theme.border;
    let danger = theme.danger;
    let fg = theme.foreground;

    let result_box = match test_state {
        UsageTestState::Idle => None,
        UsageTestState::Running => Some(
            div()
                .p_3()
                .rounded_md()
                .bg(muted_bg.opacity(0.4))
                .border_1()
                .border_color(border_col)
                .text_xs()
                .text_color(theme.muted_foreground)
                .child("명령어 실행 중..."),
        ),
        UsageTestState::Ok(out) => Some(
            div()
                .p_3()
                .rounded_md()
                .bg(rgb(0x3DD68C).opacity(0.10))
                .border_1()
                .border_color(rgb(0x3DD68C).opacity(0.45))
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .text_xs()
                        .font_semibold()
                        .text_color(rgb(0x3DD68C))
                        .child(Icon::new(IconName::CircleCheck).xsmall())
                        .child("실행 성공"),
                )
                .child(div().text_xs().text_color(fg).child(out.clone())),
        ),
        UsageTestState::Err(err) => Some(
            div()
                .p_3()
                .rounded_md()
                .bg(danger.opacity(0.10))
                .border_1()
                .border_color(danger.opacity(0.45))
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .text_xs()
                        .font_semibold()
                        .text_color(danger)
                        .child(Icon::new(IconName::CircleAlert).xsmall())
                        .child("실행 실패"),
                )
                .child(div().text_xs().text_color(fg).child(err.clone())),
        ),
    };

    section_card(title, cx)
        .child(setting_row(
            "활성화",
            "끄면 대시보드에서 해당 사용량 조회를 건너뜁니다.",
            Switch::new(switch_id)
                .checked(enabled)
                .on_change(cx.listener(move |this, checked, _, cx| {
                    match target {
                        UsageTarget::Antigravity => {
                            this.config.usage.antigravity.enabled = *checked;
                        }
                        UsageTarget::GrokBuild => {
                            this.config.usage.grokbuild.enabled = *checked;
                        }
                    }
                    this.schedule_save(cx);
                    cx.notify();
                })),
            cx,
        ))
        .child(
            div()
                .flex()
                .flex_col()
                .gap_1p5()
                .child(
                    div()
                        .text_xs()
                        .font_medium()
                        .text_color(theme.foreground)
                        .child("기본 명령어 (--json 권장)"),
                )
                .child(Input::new(cmd_input)),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap_1p5()
                .child(
                    div()
                        .text_xs()
                        .font_medium()
                        .text_color(theme.foreground)
                        .child("폴백 명령어"),
                )
                .child(Input::new(fallback_input)),
        )
        .child(
            div()
                .flex()
                .items_center()
                .justify_end()
                .child(
                    Button::new(test_btn_id)
                        .outline()
                        .small()
                        .loading(running)
                        .icon(IconName::Play)
                        .label("명령어 테스트")
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.test_usage_command(target, cx);
                        })),
                ),
        )
        .children(result_box)
}
