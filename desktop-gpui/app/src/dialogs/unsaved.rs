//! Confirm leaving unsaved layouts without making discard the default action.
use super::Dialog;
use crate::{
    design::{Type, Typography, radius, size, space},
    theme::ui_font,
    ui::{
        ButtonTone, ReadOnlyText, ScrollMetrics, ScrollReveal, action_button, dialog_shell, icon,
        overlay_scrollbar, read_only_frame, tool, tool_with_hint,
    },
    workbench::{Environment, Workbench},
};
use gpui::{prelude::*, *};
use uuid::Uuid;

pub(super) struct SaveFailure {
    origin: ReadOnlyText,
    reason: ReadOnlyText,
    remote: bool,
    copied: bool,
}

impl SaveFailure {
    pub(super) fn copy_target(&self) -> &ReadOnlyText {
        if self.reason.focused() {
            &self.reason
        } else {
            &self.origin
        }
    }
}

impl Dialog {
    pub(crate) fn unsaved_workspace(
        env: &Environment,
        error: &str,
        current: Uuid,
        count: usize,
    ) -> Self {
        let target = env.id;
        let message = if count == 1 {
            "现在退出，未保存的布局更改将丢失。".to_owned()
        } else {
            format!("现在退出，{count} 个环境中未保存的布局更改都将丢失。")
        };
        let dialog = Self::new("工作区未保存")
            .description(message)
            .footer()
            .danger_action("logout", "丢弃并退出", |v, _, w, _| {
                v.save_placement(w);
                w.remove_window();
            })
            .initial(1);
        // With no switch or save available, returning to the lock screen is cancel.
        let mut dialog = if env.locked && target == current {
            dialog.primary_action("back", "取消退出", |_, _, _, _| {})
        } else {
            let (glyph, label) = if env.locked {
                ("lock", "切换到该环境")
            } else if target == current {
                ("refresh", "重试保存")
            } else {
                ("refresh", "切换并重试保存")
            };
            dialog.action("", "取消", |_, _, _, _| {}).primary_action(
                glyph,
                label,
                move |v, _, _, cx| {
                    v.switch(target, cx);
                    if v.env.id == target && !v.env.locked {
                        v.save();
                    }
                },
            )
        };
        dialog.save_failure = Some(SaveFailure {
            origin: ReadOnlyText::new(env.title()),
            reason: ReadOnlyText::new(error.to_owned()),
            remote: env.remote.is_some(),
            copied: false,
        });
        dialog
    }
}

impl Workbench {
    pub(super) fn unsaved_workspace_panel(
        &self,
        dialog: &Dialog,
        failure: &SaveFailure,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let t = self.theme();
        let header = div()
            .flex()
            .flex_shrink_0()
            .items_start()
            .gap(px(space::LG))
            .child(
                div()
                    .size(px(size::ROW_DETAIL))
                    .flex_shrink_0()
                    .rounded(px(radius::LG))
                    .bg(rgb(t.warning_bg))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon("alertTriangle", size::ICON_LG, t.warning)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(space::XS))
                    .child(
                        div()
                            .typo(Type::TITLE)
                            .text_color(rgb(t.text_strong))
                            .child(dialog.title.clone()),
                    )
                    .child(
                        div()
                            .typo(Type::BODY)
                            .text_color(rgb(t.muted))
                            .child(dialog.description.clone()),
                    ),
            )
            .child(
                tool("dialog-dismiss", "close", "", t, false)
                    .on_click(cx.listener(|v, _, w, cx| v.dismiss(w, cx))),
            );

        dialog_shell("dialog", dialog.title.clone(), dialog.width, t)
            .aria_description(dialog.description.clone())
            .p(px(space::XXL))
            .gap(px(space::XL))
            .child(header)
            .child(failure.details(t, cx))
            .child(self.unsaved_actions(dialog, cx))
    }

    fn unsaved_actions(&self, dialog: &Dialog, cx: &mut Context<Self>) -> Div {
        let t = self.theme();
        let mut actions = div()
            .flex()
            .items_center()
            .flex_shrink_0()
            .gap(px(space::MD));
        for (index, choice) in dialog.choices.iter().enumerate() {
            let focused = index == dialog.selected;
            let discard = choice.tone == ButtonTone::Danger;
            let button = action_button(
                ("choice", index),
                choice.icon,
                choice.label.clone(),
                choice.tone,
                t,
                focused && choice.tone != ButtonTone::Primary,
            )
            .h(px(size::CONTROL_LG))
            .px(px(space::XL))
            .when(discard, |button| {
                button
                    .bg(transparent_black())
                    .shadow(Vec::new())
                    .px(px(space::XS))
                    .when(!focused, |button| button.border_color(transparent_black()))
            })
            // In high contrast the primary fill and focus color can be identical.
            .when(choice.tone == ButtonTone::Primary, |button| {
                button.relative().child(
                    div()
                        .absolute()
                        .inset(-px(space::XS))
                        .rounded(px(radius::LG))
                        .border_1()
                        .border_color(if focused {
                            rgb(t.focus).into()
                        } else {
                            transparent_black()
                        }),
                )
            })
            .when(focused, |button| button.aria_active_descendant())
            .on_click(cx.listener(move |v, _, w, cx| v.finish(Some(index), w, cx)));
            actions = actions
                .child(button)
                .when(discard, |row| row.child(div().flex_1()));
        }

        actions
    }
}

impl SaveFailure {
    fn details(&self, t: crate::theme::Theme, cx: &mut Context<Workbench>) -> Div {
        let reduced = cx.reduce_motion();
        let line = |id, value: &ReadOnlyText, text: Stateful<Div>| {
            div()
                .relative()
                .child(text.p_0().pr(px(space::MD)).overflow_y_scroll())
                .child(overlay_scrollbar(
                    id,
                    ScrollMetrics::Handle(value.scroll.clone()),
                    ScrollReveal {
                        visible: true,
                        ..Default::default()
                    },
                    t,
                    reduced,
                ))
        };
        let reason = self
            .reason
            .selectable("save-reason", "保存失败原因", t, cx)
            .font(ui_font())
            .typo(Type::BODY_STRONG)
            .text_color(rgb(t.text_strong))
            .max_h(px(Type::BODY.line * 4.));
        let origin = self
            .origin
            .selectable("save-origin", "未保存的环境", t, cx)
            .text_color(rgb(t.muted))
            .max_h(px(Type::BODY_SM.line * 3.));
        let (glyph, hint) = if self.copied {
            ("check", "已复制环境和错误信息")
        } else {
            ("copy", "复制环境和错误信息")
        };
        read_only_frame(t, self.origin.focused() || self.reason.focused())
            .flex_none()
            .flex()
            .items_center()
            .gap(px(space::LG))
            .pl(px(space::LG))
            .pr(px(space::MD))
            .py(px(space::LG))
            .child(icon(
                if self.remote { "server" } else { "computer" },
                size::ICON_MD,
                t.icon,
            ))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(space::XXS))
                    .child(line("save-reason", &self.reason, reason))
                    .child(line("save-origin", &self.origin, origin)),
            )
            .child(
                tool_with_hint("copy-save-failure", glyph, "", t, self.copied, hint).on_click(
                    cx.listener(|v, _, _, cx| {
                        if let Some(failure) =
                            v.dialogs.last_mut().and_then(|d| d.save_failure.as_mut())
                        {
                            if !v.smoke {
                                cx.write_to_clipboard(ClipboardItem::new_string(format!(
                                    "{}\n{}",
                                    failure.origin.value(),
                                    failure.reason.value()
                                )));
                            }
                            failure.copied = true;
                            cx.notify();
                        }
                    }),
                ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::{ButtonTone, Dialog, Environment, Uuid};

    fn environment() -> Environment {
        Environment {
            id: Uuid::new_v4(),
            settings: Default::default(),
            doc: crate::workspace::model::initial(),
            panes: Default::default(),
            tools: Default::default(),
            queue: None,
            profiles: Vec::new(),
            locked: false,
            remote: None,
            last_input: std::time::Instant::now(),
        }
    }

    #[test]
    fn enter_cancels_and_navigation_follows_the_visible_actions() {
        let env = environment();
        let mut d = Dialog::unsaved_workspace(&env, "写入失败", env.id, 1);
        assert_eq!(d.choices[d.enter_choice()].label, "取消");
        assert!(d.navigate("right", false, false));
        assert_eq!(d.choices[d.enter_choice()].label, "重试保存");
        assert!(d.navigate("left", false, false));
        assert!(d.navigate("tab", true, false));
        assert_eq!(d.choices[d.enter_choice()].tone, ButtonTone::Danger);
        let mut form = Dialog::new("重命名").field("名称", "布局");
        assert!(!form.navigate("left", false, false));
    }

    #[test]
    fn exit_scope_and_recovery_reflect_the_affected_environments() {
        let mut env = environment();
        let other = Uuid::new_v4();
        let d = Dialog::unsaved_workspace(&env, "写入失败", other, 3);
        assert!(d.description.contains("3 个环境"));
        assert_eq!(d.choices[2].label, "切换并重试保存");
        env.locked = true;
        let d = Dialog::unsaved_workspace(&env, "写入失败", other, 1);
        assert_eq!(d.choices[2].label, "切换到该环境");
        let d = Dialog::unsaved_workspace(&env, "写入失败", env.id, 1);
        assert_eq!(d.choices.len(), 2);
        assert_eq!(d.choices[d.enter_choice()].label, "取消退出");
    }

    #[test]
    fn copy_uses_the_focused_value_and_preserves_multiline_errors() {
        let env = environment();
        let error = "读写错误\n  /very long path/工作区.json\n".repeat(30);
        let d = Dialog::unsaved_workspace(&env, &error, env.id, 1);
        assert_eq!(d.copy_target().unwrap().value(), "本机");
        d.save_failure.as_ref().unwrap().reason.select_all();
        assert_eq!(
            d.copy_target().unwrap().selected_text(),
            Some(error.as_str())
        );
    }
}
