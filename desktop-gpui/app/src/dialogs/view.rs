use crate::{
    ui::{icon, tool},
    workbench::Workbench,
};
use gpui::{prelude::*, *};

impl Workbench {
    pub fn dialog_view(&self, a11y: bool, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme();
        let Some(d) = self.dialogs.last() else {
            return div().into_any_element();
        };
        let mut body = div()
            .id("dialog-content")
            .flex()
            .flex_col()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&d.scroll)
            .gap_2()
            .px_4()
            .pb_3();
        if !d.description.is_empty() {
            body = body.child(
                div()
                    .flex_shrink_0()
                    .text_color(rgb(t.muted))
                    .text_sm()
                    .line_height(px(20.))
                    .child(d.description.clone()),
            );
        }
        for (i, field) in d.fields.iter().enumerate() {
            let active = d.selected == i;
            let range = field.range();
            let mut content = div()
                .flex()
                .items_center()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap();
            if active {
                let pre = field.visible(0..range.start);
                let marked = if field.secret {
                    "•".repeat(self.marked.chars().count())
                } else {
                    self.marked.to_string()
                };
                let entity = cx.weak_entity();
                content = content
                    .child(
                        div()
                            .min_w_0()
                            .overflow_hidden()
                            .flex()
                            .justify_end()
                            .child(pre),
                    )
                    .when(!range.is_empty(), |d| {
                        d.child(
                            div()
                                .bg(rgb(t.selection))
                                .child(field.visible(range.clone())),
                        )
                    })
                    .child(
                        div()
                            .flex_shrink_0()
                            .text_color(rgb(t.accent))
                            .child(marked),
                    )
                    .child(
                        canvas(
                            move |bounds, _, cx| {
                                let _ = entity.update(cx, |view, _| view.caret = Some(bounds));
                            },
                            move |bounds, _, window, _| {
                                window.paint_quad(fill(bounds, rgb(t.accent)))
                            },
                        )
                        .w(px(1.))
                        .h(px(17.))
                        .flex_shrink_0(),
                    )
                    .child(field.visible(range.end..field.text.len()));
            } else {
                content = content.child(field.visible(0..field.text.len()))
            }
            body = body.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(t.muted))
                            .child(field.label.clone()),
                    )
                    .child(
                        div()
                            .id(("field", i))
                            .role(if field.secret {
                                Role::PasswordInput
                            } else {
                                Role::TextInput
                            })
                            .aria_label(field.label.clone())
                            .when(a11y && !field.secret, |d| {
                                d.aria_value(field.value().to_owned())
                            })
                            .when(active, |d| d.aria_active_descendant())
                            .flex()
                            .items_center()
                            .h(px(34.))
                            .px_2()
                            .rounded_md()
                            .bg(rgb(t.canvas))
                            .border_1()
                            .border_color(rgb(if active { t.focus } else { t.border }))
                            .cursor_text()
                            .child(content)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |view, _, _, cx| {
                                    if let Some(d) = view.dialogs.last_mut() {
                                        d.selected = i;
                                    }
                                    view.marked.abandon();
                                    cx.notify();
                                }),
                            ),
                    ),
            );
        }
        if let Some(error) = d.error.as_ref().or(self.notice.as_ref()) {
            body = body.child(div().text_color(rgb(t.danger)).child(error.clone()));
        }
        for (i, choice) in d.choices.iter().enumerate() {
            let active = i + d.fields.len() == d.selected;
            let primary = i == 0 && !d.fields.is_empty();
            body = body.child(
                div()
                    .id(("choice", i))
                    .role(Role::Button)
                    .aria_label(choice.label.clone())
                    .when(active, |d| d.aria_active_descendant())
                    .flex()
                    .flex_shrink_0()
                    .gap_2()
                    .items_center()
                    .min_h(px(32.))
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .cursor_pointer()
                    .border_1()
                    .border_color(rgb(if active { t.focus } else { t.subtle }))
                    .bg(rgb(if active || primary {
                        t.accent_bg
                    } else {
                        t.raised
                    }))
                    .text_color(rgb(if active || primary { t.accent } else { t.text }))
                    .hover(move |style| style.bg(rgb(t.hover)))
                    .child(icon(
                        choice.icon,
                        15.,
                        if active || primary { t.accent } else { t.muted },
                    ))
                    .child(div().flex_1().min_w_0().child(choice.label.clone()))
                    .on_click(
                        cx.listener(move |view, _, window, cx| view.finish(Some(i), window, cx)),
                    ),
            );
        }
        let panel =
            div()
                .id("dialog")
                .role(Role::Dialog)
                .aria_label(d.title.clone())
                .flex()
                .flex_col()
                .w(px(d.width))
                .max_w(relative(0.92))
                .max_h(relative(0.86))
                .rounded_lg()
                .bg(rgb(t.surface))
                .border_1()
                .border_color(rgb(t.border))
                .shadow_lg()
                .child(
                    div()
                        .flex()
                        .flex_shrink_0()
                        .items_center()
                        .justify_between()
                        .h(px(48.))
                        .px_4()
                        .child(
                            div()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(15.))
                                .min_w_0()
                                .truncate()
                                .child(d.title.clone()),
                        )
                        .when(!d.persistent, |bar| {
                            bar.child(tool("dialog-dismiss", "close", "", t, false).on_click(
                                cx.listener(|view, _, window, cx| view.dismiss(window, cx)),
                            ))
                        }),
                )
                .child(body);
        div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgba(0x0000007a))
            .occlude()
            .child(panel)
            .into_any_element()
    }
}
