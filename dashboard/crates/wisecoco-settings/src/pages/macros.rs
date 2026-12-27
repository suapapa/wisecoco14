use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::input::Input;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme, Disableable, Icon, IconName, Sizable, StyledExt};
use gpui_kit::{
    Context, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled,
    div, prelude::FluentBuilder, px,
};
use wisecoco_config::key_action::{KeyAction, Modifier, lookup_keycode};
use wisecoco_config::{MacroButton, MacroTab};

use crate::app::{ACCENT_SWATCHES, SettingsApp, hex_color_u32};
use crate::pages::{page_header, section_card};

const QUICK_KEYS: &[&str] = &[
    "esc", "tab", "return", "space", "backspace", "fn", "c", "v", "z", "up", "down",
];

pub fn render(app: &SettingsApp, cx: &mut Context<SettingsApp>) -> impl IntoElement {
    let theme = cx.theme();
    let border_col = theme.border;
    let muted_bg = theme.muted;
    let muted_fg = theme.muted_foreground;
    let fg = theme.foreground;
    let primary = theme.primary;
    let danger = theme.danger;

    let tab_count = app.config.macros.tabs.len();
    let sel_ti = app.selected_tab_idx.min(tab_count.saturating_sub(1));
    let active_tab_id = app.config.macros.active_tab.clone();
    let cols = app.config.macros.grid.columns.clamp(1, 8);
    let rows = app.config.macros.grid.rows.clamp(1, 8);
    let total_slots = cols * rows;

    let cur_tab = app.config.macros.tabs.get(sel_ti).cloned();
    let sel_btn = app
        .selected_btn_idx
        .and_then(|bi| cur_tab.as_ref()?.buttons.get(bi).cloned());

    let is_active_on_dash = cur_tab
        .as_ref()
        .is_some_and(|t| t.id == active_tab_id);

    div()
        .flex()
        .flex_col()
        .gap_5()
        .child(page_header(
            "매크로 패드",
            "탭, 그리드 크기, 각 터치 버튼의 텍스트/단축키 동작을 시각적으로 편집합니다.",
            cx,
        ))
        // Tab bar & grid controls
        .child(
            section_card("탭 및 그리드 설정", cx)
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_2()
                        .children(app.config.macros.tabs.iter().enumerate().map(|(ti, tab)| {
                            let is_sel = ti == sel_ti;
                            let is_dash_active = tab.id == active_tab_id;
                            let dot = hex_color_u32(&tab.accent);
                            div()
                                .id(("macro-tab-pill", ti))
                                .flex()
                                .items_center()
                                .gap_1p5()
                                .px_3()
                                .py_1p5()
                                .rounded_md()
                                .cursor_pointer()
                                .text_sm()
                                .border_1()
                                .when(is_sel, |d| {
                                    d.border_color(dot)
                                        .bg(dot.opacity(0.16))
                                        .font_semibold()
                                        .text_color(fg)
                                })
                                .when(!is_sel, |d| {
                                    d.border_color(border_col)
                                        .bg(muted_bg.opacity(0.3))
                                        .text_color(muted_fg)
                                        .hover(|s| s.text_color(fg).border_color(dot.opacity(0.6)))
                                })
                                .child(div().w(px(8.0)).h(px(8.0)).rounded_full().bg(dot))
                                .child(tab.label.clone())
                                .when(is_dash_active, |d| {
                                    d.child(Icon::new(IconName::StarFill).xsmall().text_color(dot))
                                })
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.selected_tab_idx = ti;
                                    this.selected_btn_idx = this
                                        .config
                                        .macros
                                        .tabs
                                        .get(ti)
                                        .and_then(|t| if t.buttons.is_empty() { None } else { Some(0) });
                                    this.sync_macro_inputs(window, cx);
                                    cx.notify();
                                }))
                        }))
                        .child(
                            Button::new("tab-add")
                                .outline()
                                .xsmall()
                                .icon(IconName::Plus)
                                .label("탭 추가")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    let n = this.config.macros.tabs.len() + 1;
                                    let new_tab = MacroTab {
                                        id: format!("tab-{n}"),
                                        label: format!("새 탭 {n}"),
                                        accent: "#4CC2FF".to_string(),
                                        buttons: vec![default_macro_button()],
                                    };
                                    this.config.macros.tabs.push(new_tab);
                                    this.selected_tab_idx = this.config.macros.tabs.len() - 1;
                                    this.selected_btn_idx = Some(0);
                                    this.sync_macro_inputs(window, cx);
                                    this.schedule_save(cx);
                                    cx.notify();
                                })),
                        ),
                )
                .when_some(cur_tab.clone(), |d, tab| {
                    d.child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_end()
                            .gap_3()
                            .pt_2()
                            .border_t_1()
                            .border_color(border_col)
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .w(px(160.0))
                                    .child(field_label("탭 이름", cx))
                                    .child(Input::new(&app.tab_label_input)),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .w(px(150.0))
                                    .child(field_label("탭 ID", cx))
                                    .child(Input::new(&app.tab_id_input)),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .child(field_label("탭 강조색", cx))
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap_1p5()
                                            .children(render_swatches(
                                                "tab-swatch",
                                                &tab.accent,
                                                |this, hex, window, cx| {
                                                    if let Some(t) = this
                                                        .config
                                                        .macros
                                                        .tabs
                                                        .get_mut(this.selected_tab_idx)
                                                    {
                                                        t.accent = hex.to_string();
                                                        this.sync_macro_inputs(window, cx);
                                                        this.schedule_save(cx);
                                                        cx.notify();
                                                    }
                                                },
                                                cx,
                                            ))
                                            .child(
                                                div()
                                                    .w(px(96.0))
                                                    .child(Input::new(&app.tab_accent_input)),
                                            ),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .ml_auto()
                                    .child(
                                        Button::new("tab-set-active")
                                            .small()
                                            .map(|b| {
                                                if is_active_on_dash {
                                                    b.primary().disabled(true)
                                                } else {
                                                    b.outline()
                                                }
                                            })
                                            .icon(if is_active_on_dash {
                                                IconName::StarFill
                                            } else {
                                                IconName::Star
                                            })
                                            .label(if is_active_on_dash {
                                                "활성 탭"
                                            } else {
                                                "활성 탭으로 지정"
                                            })
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                if let Some(t) = this
                                                    .config
                                                    .macros
                                                    .tabs
                                                    .get(this.selected_tab_idx)
                                                {
                                                    this.config.macros.active_tab = t.id.clone();
                                                    this.schedule_save(cx);
                                                    cx.notify();
                                                }
                                            })),
                                    )
                                    .child(
                                        Button::new("tab-left")
                                            .outline()
                                            .small()
                                            .icon(IconName::ChevronLeft)
                                            .disabled(sel_ti == 0)
                                            .tooltip("탭 왼쪽으로 이동")
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                let i = this.selected_tab_idx;
                                                if i > 0 && i < this.config.macros.tabs.len() {
                                                    this.config.macros.tabs.swap(i - 1, i);
                                                    this.selected_tab_idx = i - 1;
                                                    this.sync_macro_inputs(window, cx);
                                                    this.schedule_save(cx);
                                                    cx.notify();
                                                }
                                            })),
                                    )
                                    .child(
                                        Button::new("tab-right")
                                            .outline()
                                            .small()
                                            .icon(IconName::ChevronRight)
                                            .disabled(sel_ti + 1 >= tab_count)
                                            .tooltip("탭 오른쪽으로 이동")
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                let i = this.selected_tab_idx;
                                                if i + 1 < this.config.macros.tabs.len() {
                                                    this.config.macros.tabs.swap(i, i + 1);
                                                    this.selected_tab_idx = i + 1;
                                                    this.sync_macro_inputs(window, cx);
                                                    this.schedule_save(cx);
                                                    cx.notify();
                                                }
                                            })),
                                    )
                                    .child(
                                        Button::new("tab-delete")
                                            .danger()
                                            .outline()
                                            .small()
                                            .icon(IconName::Delete)
                                            .disabled(tab_count <= 1)
                                            .tooltip("현재 탭 삭제")
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                if this.config.macros.tabs.len() <= 1 {
                                                    return;
                                                }
                                                let i = this.selected_tab_idx;
                                                let removed = this.config.macros.tabs.remove(i);
                                                this.selected_tab_idx = i
                                                    .min(this.config.macros.tabs.len() - 1);
                                                if this.config.macros.active_tab == removed.id
                                                    && let Some(first) =
                                                        this.config.macros.tabs.first()
                                                {
                                                    this.config.macros.active_tab =
                                                        first.id.clone();
                                                }
                                                this.selected_btn_idx = this
                                                    .config
                                                    .macros
                                                    .tabs
                                                    .get(this.selected_tab_idx)
                                                    .and_then(|t| {
                                                        if t.buttons.is_empty() {
                                                            None
                                                        } else {
                                                            Some(0)
                                                        }
                                                    });
                                                this.sync_macro_inputs(window, cx);
                                                this.schedule_save(cx);
                                                cx.notify();
                                            })),
                                    ),
                            ),
                    )
                })
                // Grid dimensions
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_6()
                        .pt_2()
                        .border_t_1()
                        .border_color(border_col)
                        .child(render_stepper(
                            "cols",
                            "열 (Columns)",
                            cols,
                            1,
                            8,
                            |this, delta, cx| {
                                let next =
                                    (this.config.macros.grid.columns as isize + delta).clamp(1, 8)
                                        as usize;
                                this.config.macros.grid.columns = next;
                                this.schedule_save(cx);
                                cx.notify();
                            },
                            cx,
                        ))
                        .child(render_stepper(
                            "rows",
                            "행 (Rows)",
                            rows,
                            1,
                            8,
                            |this, delta, cx| {
                                let next =
                                    (this.config.macros.grid.rows as isize + delta).clamp(1, 8)
                                        as usize;
                                this.config.macros.grid.rows = next;
                                this.schedule_save(cx);
                                cx.notify();
                            },
                            cx,
                        ))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .text_xs()
                                        .font_medium()
                                        .text_color(fg)
                                        .child("뱃지 줄 표시"),
                                )
                                .child(
                                    Switch::new("grid-badge-row")
                                        .checked(app.config.macros.grid.show_badge_row)
                                        .on_change(cx.listener(|this, checked, _, cx| {
                                            this.config.macros.grid.show_badge_row = *checked;
                                            this.schedule_save(cx);
                                            cx.notify();
                                        })),
                                ),
                        ),
                ),
        )
        // Visual grid + button inspector
        .when_some(cur_tab, |d, tab| {
            d.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_4()
                    .child(
                        section_card("버튼 배치 (클릭하여 편집)", cx).child(
                            div()
                                .grid()
                                .grid_cols(cols as u16)
                                .gap_2()
                                .children((0..total_slots).map(|slot_ix| {
                                    if let Some(btn) = tab.buttons.get(slot_ix) {
                                        let is_sel = app.selected_btn_idx == Some(slot_ix);
                                        let accent = hex_color_u32(&btn.accent);
                                        let summary = btn.action.to_string();
                                        div()
                                            .id(("macro-slot", slot_ix))
                                            .flex()
                                            .flex_col()
                                            .gap_1()
                                            .p_2p5()
                                            .min_h(px(74.0))
                                            .rounded_md()
                                            .cursor_pointer()
                                            .border_2()
                                            .when(is_sel, |el| {
                                                el.border_color(accent).bg(accent.opacity(0.16))
                                            })
                                            .when(!is_sel, |el| {
                                                el.border_color(border_col)
                                                    .bg(muted_bg.opacity(0.3))
                                                    .hover(|s| {
                                                        s.border_color(accent.opacity(0.65))
                                                    })
                                            })
                                            .child(
                                                div()
                                                    .flex()
                                                    .items_center()
                                                    .justify_between()
                                                    .gap_1()
                                                    .child(
                                                        div()
                                                            .flex()
                                                            .items_center()
                                                            .gap_1p5()
                                                            .min_w_0()
                                                            .child(
                                                                div()
                                                                    .w(px(6.0))
                                                                    .h(px(14.0))
                                                                    .rounded_sm()
                                                                    .bg(accent),
                                                            )
                                                            .child(
                                                                div()
                                                                    .text_xs()
                                                                    .font_semibold()
                                                                    .text_color(fg)
                                                                    .truncate()
                                                                    .child(btn.label.clone()),
                                                            ),
                                                    )
                                                    .when(btn.featured, |el| {
                                                        el.child(
                                                            Icon::new(IconName::StarFill)
                                                                .xsmall()
                                                                .text_color(accent),
                                                        )
                                                    }),
                                            )
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .text_color(muted_fg)
                                                    .truncate()
                                                    .child(btn.subtitle.clone()),
                                            )
                                            .child(
                                                div()
                                                    .mt_auto()
                                                    .text_xs()
                                                    .text_color(accent.opacity(0.9))
                                                    .truncate()
                                                    .child(summary),
                                            )
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                this.selected_btn_idx = Some(slot_ix);
                                                this.sync_macro_inputs(window, cx);
                                                cx.notify();
                                            }))
                                            .into_any_element()
                                    } else {
                                        div()
                                            .id(("macro-empty", slot_ix))
                                            .flex()
                                            .flex_col()
                                            .items_center()
                                            .justify_center()
                                            .min_h(px(74.0))
                                            .rounded_md()
                                            .cursor_pointer()
                                            .border_1()
                                            .border_dashed()
                                            .border_color(border_col)
                                            .text_xs()
                                            .text_color(muted_fg)
                                            .hover(|s| {
                                                s.border_color(primary)
                                                    .text_color(primary)
                                                    .bg(primary.opacity(0.06))
                                            })
                                            .child("+ 빈 슬롯")
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                if let Some(t) = this
                                                    .config
                                                    .macros
                                                    .tabs
                                                    .get_mut(this.selected_tab_idx)
                                                {
                                                    t.buttons.push(default_macro_button());
                                                    this.selected_btn_idx =
                                                        Some(t.buttons.len() - 1);
                                                    this.sync_macro_inputs(window, cx);
                                                    this.schedule_save(cx);
                                                    cx.notify();
                                                }
                                            }))
                                            .into_any_element()
                                    }
                                })),
                        ),
                    )
                    // Selected button inspector
                    .when_some(sel_btn, |d, btn| {
                        let bi = app.selected_btn_idx.unwrap_or(0);
                        let total_btns = tab.buttons.len();
                        let is_text = matches!(btn.action, KeyAction::Text { .. });
                        d.child(
                            section_card("선택된 버튼 편집", cx)
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(muted_fg)
                                                .child(format!("슬롯 #{}", bi + 1)),
                                        )
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap_1()
                                                .child(
                                                    Button::new("btn-move-prev")
                                                        .outline()
                                                        .xsmall()
                                                        .icon(IconName::ArrowUp)
                                                        .label("앞으로")
                                                        .disabled(bi == 0)
                                                        .on_click(cx.listener(
                                                            move |this, _, window, cx| {
                                                                if let Some(t) = this
                                                                    .config
                                                                    .macros
                                                                    .tabs
                                                                    .get_mut(this.selected_tab_idx)
                                                                    && bi > 0
                                                                    && bi < t.buttons.len()
                                                                {
                                                                    t.buttons.swap(bi - 1, bi);
                                                                    this.selected_btn_idx =
                                                                        Some(bi - 1);
                                                                    this.sync_macro_inputs(
                                                                        window, cx,
                                                                    );
                                                                    this.schedule_save(cx);
                                                                    cx.notify();
                                                                }
                                                            },
                                                        )),
                                                )
                                                .child(
                                                    Button::new("btn-move-next")
                                                        .outline()
                                                        .xsmall()
                                                        .icon(IconName::ArrowDown)
                                                        .label("뒤로")
                                                        .disabled(bi + 1 >= total_btns)
                                                        .on_click(cx.listener(
                                                            move |this, _, window, cx| {
                                                                if let Some(t) = this
                                                                    .config
                                                                    .macros
                                                                    .tabs
                                                                    .get_mut(this.selected_tab_idx)
                                                                    && bi + 1 < t.buttons.len()
                                                                {
                                                                    t.buttons.swap(bi, bi + 1);
                                                                    this.selected_btn_idx =
                                                                        Some(bi + 1);
                                                                    this.sync_macro_inputs(
                                                                        window, cx,
                                                                    );
                                                                    this.schedule_save(cx);
                                                                    cx.notify();
                                                                }
                                                            },
                                                        )),
                                                )
                                                .child(
                                                    Button::new("btn-dup")
                                                        .outline()
                                                        .xsmall()
                                                        .icon(IconName::Copy)
                                                        .label("복제")
                                                        .on_click(cx.listener(
                                                            move |this, _, window, cx| {
                                                                if let Some(t) = this
                                                                    .config
                                                                    .macros
                                                                    .tabs
                                                                    .get_mut(this.selected_tab_idx)
                                                                    && let Some(orig) =
                                                                        t.buttons.get(bi).cloned()
                                                                {
                                                                    t.buttons
                                                                        .insert(bi + 1, orig);
                                                                    this.selected_btn_idx =
                                                                        Some(bi + 1);
                                                                    this.sync_macro_inputs(
                                                                        window, cx,
                                                                    );
                                                                    this.schedule_save(cx);
                                                                    cx.notify();
                                                                }
                                                            },
                                                        )),
                                                )
                                                .child(
                                                    Button::new("btn-del")
                                                        .danger()
                                                        .outline()
                                                        .xsmall()
                                                        .icon(IconName::Delete)
                                                        .label("삭제")
                                                        .on_click(cx.listener(
                                                            move |this, _, window, cx| {
                                                                if let Some(t) = this
                                                                    .config
                                                                    .macros
                                                                    .tabs
                                                                    .get_mut(this.selected_tab_idx)
                                                                    && bi < t.buttons.len()
                                                                {
                                                                    t.buttons.remove(bi);
                                                                    this.selected_btn_idx =
                                                                        if t.buttons.is_empty() {
                                                                            None
                                                                        } else {
                                                                            Some(
                                                                                bi.min(
                                                                                    t.buttons.len()
                                                                                        - 1,
                                                                                ),
                                                                            )
                                                                        };
                                                                    this.sync_macro_inputs(
                                                                        window, cx,
                                                                    );
                                                                    this.schedule_save(cx);
                                                                    cx.notify();
                                                                }
                                                            },
                                                        )),
                                                ),
                                        ),
                                )
                                .child(
                                    div()
                                        .grid()
                                        .grid_cols(2)
                                        .gap_3()
                                        .child(
                                            div()
                                                .flex()
                                                .flex_col()
                                                .gap_1()
                                                .child(field_label("라벨", cx))
                                                .child(Input::new(&app.btn_label_input)),
                                        )
                                        .child(
                                            div()
                                                .flex()
                                                .flex_col()
                                                .gap_1()
                                                .child(field_label("설명 (Subtitle)", cx))
                                                .child(Input::new(&app.btn_subtitle_input)),
                                        ),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .flex_wrap()
                                        .items_center()
                                        .justify_between()
                                        .gap_4()
                                        .child(
                                            div()
                                                .flex()
                                                .flex_col()
                                                .gap_1()
                                                .child(field_label("강조색", cx))
                                                .child(
                                                    div()
                                                        .flex()
                                                        .items_center()
                                                        .gap_1p5()
                                                        .children(render_swatches(
                                                            "btn-swatch",
                                                            &btn.accent,
                                                            |this, hex, window, cx| {
                                                                if let Some(b) =
                                                                    this.selected_button_mut()
                                                                {
                                                                    b.accent = hex.to_string();
                                                                    this.sync_macro_inputs(
                                                                        window, cx,
                                                                    );
                                                                    this.schedule_save(cx);
                                                                    cx.notify();
                                                                }
                                                            },
                                                            cx,
                                                        ))
                                                        .child(
                                                            div().w(px(100.0)).child(
                                                                Input::new(&app.btn_accent_input),
                                                            ),
                                                        ),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap_2()
                                                .child(field_label("강조 표시 (Featured)", cx))
                                                .child(
                                                    Switch::new("btn-featured")
                                                        .checked(btn.featured)
                                                        .on_change(cx.listener(
                                                            |this, checked, _, cx| {
                                                                if let Some(b) =
                                                                    this.selected_button_mut()
                                                                {
                                                                    b.featured = *checked;
                                                                    this.schedule_save(cx);
                                                                    cx.notify();
                                                                }
                                                            },
                                                        )),
                                                ),
                                        ),
                                )
                                // Action type selector
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap_3()
                                        .pt_2()
                                        .border_t_1()
                                        .border_color(border_col)
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap_2()
                                                .child(field_label("동작 종류", cx))
                                                .child(
                                                    Button::new("act-text")
                                                        .small()
                                                        .map(|b| {
                                                            if is_text {
                                                                b.primary()
                                                            } else {
                                                                b.outline()
                                                            }
                                                        })
                                                        .label("텍스트 입력 (Text)")
                                                        .on_click(cx.listener(
                                                            |this, _, window, cx| {
                                                                if let Some(b) =
                                                                    this.selected_button_mut()
                                                                    && !matches!(
                                                                        b.action,
                                                                        KeyAction::Text { .. }
                                                                    )
                                                                {
                                                                    b.action = KeyAction::Text {
                                                                        value: String::new(),
                                                                        enter: true,
                                                                    };
                                                                    this.sync_macro_inputs(
                                                                        window, cx,
                                                                    );
                                                                    this.schedule_save(cx);
                                                                    cx.notify();
                                                                }
                                                            },
                                                        )),
                                                )
                                                .child(
                                                    Button::new("act-key")
                                                        .small()
                                                        .map(|b| {
                                                            if !is_text {
                                                                b.primary()
                                                            } else {
                                                                b.outline()
                                                            }
                                                        })
                                                        .label("단축키 (Key)")
                                                        .on_click(cx.listener(
                                                            |this, _, window, cx| {
                                                                if let Some(b) =
                                                                    this.selected_button_mut()
                                                                    && !matches!(
                                                                        b.action,
                                                                        KeyAction::Key { .. }
                                                                    )
                                                                {
                                                                    b.action = KeyAction::Key {
                                                                        modifiers: Vec::new(),
                                                                        key: "esc".to_string(),
                                                                    };
                                                                    this.sync_macro_inputs(
                                                                        window, cx,
                                                                    );
                                                                    this.schedule_save(cx);
                                                                    cx.notify();
                                                                }
                                                            },
                                                        )),
                                                ),
                                        )
                                        .map(|el| match &btn.action {
                                            KeyAction::Text { enter, .. } => el
                                                .child(
                                                    div()
                                                        .flex()
                                                        .flex_col()
                                                        .gap_1()
                                                        .child(field_label("입력할 텍스트", cx))
                                                        .child(Input::new(
                                                            &app.btn_action_value_input,
                                                        )),
                                                )
                                                .child(
                                                    div()
                                                        .flex()
                                                        .items_center()
                                                        .gap_2()
                                                        .child(field_label(
                                                            "입력 후 Enter 전송",
                                                            cx,
                                                        ))
                                                        .child(
                                                            Switch::new("btn-action-enter")
                                                                .checked(*enter)
                                                                .on_change(cx.listener(
                                                                    |this, checked, _, cx| {
                                                                        if let Some(b) = this
                                                                            .selected_button_mut()
                                                                            && let KeyAction::Text {
                                                                                enter,
                                                                                ..
                                                                            } = &mut b.action
                                                                        {
                                                                            *enter = *checked;
                                                                            this.schedule_save(cx);
                                                                            cx.notify();
                                                                        }
                                                                    },
                                                                )),
                                                        ),
                                                ),
                                            KeyAction::Key { modifiers, key } => {
                                                let key_valid = lookup_keycode(key).is_some();
                                                el.child(
                                                    div()
                                                        .flex()
                                                        .flex_col()
                                                        .gap_1p5()
                                                        .child(field_label("보조 키 (Modifiers)", cx))
                                                        .child(
                                                            div().flex().flex_wrap().gap_1p5().children(
                                                                Modifier::ALL.into_iter().map(|m| {
                                                                    let active =
                                                                        modifiers.contains(&m);
                                                                    Button::new(("mod", m as usize))
                                                                        .xsmall()
                                                                        .map(|b| {
                                                                            if active {
                                                                                b.primary()
                                                                            } else {
                                                                                b.outline()
                                                                            }
                                                                        })
                                                                        .label(m.label())
                                                                        .on_click(cx.listener(
                                                                            move |this, _, _, cx| {
                                                                                if let Some(b) = this
                                                                                    .selected_button_mut()
                                                                                    && let KeyAction::Key {
                                                                                        modifiers,
                                                                                        ..
                                                                                    } = &mut b.action
                                                                                {
                                                                                    if let Some(pos) =
                                                                                        modifiers
                                                                                            .iter()
                                                                                            .position(|x| *x == m)
                                                                                    {
                                                                                        modifiers.remove(pos);
                                                                                    } else {
                                                                                        modifiers.push(m);
                                                                                    }
                                                                                    this.schedule_save(cx);
                                                                                    cx.notify();
                                                                                }
                                                                            },
                                                                        ))
                                                                }),
                                                            ),
                                                        ),
                                                )
                                                .child(
                                                    div()
                                                        .flex()
                                                        .flex_col()
                                                        .gap_1p5()
                                                        .child(field_label("키 이름", cx))
                                                        .child(
                                                            div()
                                                                .flex()
                                                                .items_center()
                                                                .gap_2()
                                                                .child(
                                                                    div().w(px(180.0)).child(
                                                                        Input::new(
                                                                            &app.btn_action_value_input,
                                                                        ),
                                                                    ),
                                                                )
                                                                .when(!key_valid, |el| {
                                                                    el.child(
                                                                        div()
                                                                            .flex()
                                                                            .items_center()
                                                                            .gap_1()
                                                                            .text_xs()
                                                                            .text_color(danger)
                                                                            .child(
                                                                                Icon::new(
                                                                                    IconName::CircleAlert,
                                                                                )
                                                                                .xsmall(),
                                                                            )
                                                                            .child("지원되지 않는 키 이름"),
                                                                    )
                                                                }),
                                                        )
                                                        .child(
                                                            div().flex().flex_wrap().gap_1().children(
                                                                QUICK_KEYS.iter().enumerate().map(
                                                                    |(ki, kname)| {
                                                                        let k = *kname;
                                                                        Button::new(("qk", ki))
                                                                            .ghost()
                                                                            .xsmall()
                                                                            .label(k)
                                                                            .on_click(cx.listener(
                                                                                move |this, _, window, cx| {
                                                                                    if let Some(b) = this
                                                                                        .selected_button_mut()
                                                                                        && let KeyAction::Key {
                                                                                            key,
                                                                                            ..
                                                                                        } = &mut b.action
                                                                                    {
                                                                                        *key = k.to_string();
                                                                                        this.sync_macro_inputs(window, cx);
                                                                                        this.schedule_save(cx);
                                                                                        cx.notify();
                                                                                    }
                                                                                },
                                                                            ))
                                                                    },
                                                                ),
                                                            ),
                                                        ),
                                                )
                                            }
                                        }),
                                ),
                        )
                    }),
            )
        })
}

fn default_macro_button() -> MacroButton {
    MacroButton {
        label: "새 버튼".to_string(),
        subtitle: "설명 입력".to_string(),
        accent: "#4CC2FF".to_string(),
        featured: false,
        action: KeyAction::Text {
            value: String::new(),
            enter: true,
        },
    }
}

fn field_label(text: &'static str, cx: &gpui_kit::App) -> impl IntoElement {
    div()
        .text_xs()
        .font_medium()
        .text_color(cx.theme().muted_foreground)
        .child(text)
}

fn render_stepper(
    id: &'static str,
    label: &'static str,
    value: usize,
    min: usize,
    max: usize,
    on_step: fn(&mut SettingsApp, isize, &mut Context<SettingsApp>),
    cx: &mut Context<SettingsApp>,
) -> impl IntoElement {
    let fg = cx.theme().foreground;
    div()
        .flex()
        .items_center()
        .gap_2()
        .child(field_label(label, cx))
        .child(
            Button::new((id, 0usize))
                .outline()
                .xsmall()
                .icon(IconName::Minus)
                .disabled(value <= min)
                .on_click(cx.listener(move |this, _, _, cx| on_step(this, -1, cx))),
        )
        .child(
            div()
                .w(px(24.0))
                .text_center()
                .text_sm()
                .font_semibold()
                .text_color(fg)
                .child(value.to_string()),
        )
        .child(
            Button::new((id, 1usize))
                .outline()
                .xsmall()
                .icon(IconName::Plus)
                .disabled(value >= max)
                .on_click(cx.listener(move |this, _, _, cx| on_step(this, 1, cx))),
        )
}

fn render_swatches(
    prefix: &'static str,
    current_hex: &str,
    on_pick: fn(&mut SettingsApp, &'static str, &mut gpui_kit::Window, &mut Context<SettingsApp>),
    cx: &mut Context<SettingsApp>,
) -> Vec<gpui_kit::AnyElement> {
    let cur_norm = current_hex.trim().to_ascii_lowercase();
    let ring = cx.theme().foreground;
    ACCENT_SWATCHES
        .iter()
        .enumerate()
        .map(|(i, hex)| {
            let h = *hex;
            let active = cur_norm == h.to_ascii_lowercase();
            div()
                .id((prefix, i))
                .w(px(20.0))
                .h(px(20.0))
                .rounded_full()
                .cursor_pointer()
                .bg(hex_color_u32(h))
                .when(active, |d| d.border_2().border_color(ring))
                .on_click(cx.listener(move |this, _, window, cx| on_pick(this, h, window, cx)))
                .into_any_element()
        })
        .collect()
}
