//! Configure a key draft. Only saving the parent credential generates the key.
use super::editor::{CredentialView, PrivateKeyDraft};
use crate::{
    design::{Type, Typography, opacity, radius, size, space},
    dialogs::{Dialog, Field},
    ui::{badge, section_heading},
    workbench::Workbench,
};
use gpui::{prelude::*, *};
use qterm_core::domain::credential::GeneratedPrivateKeyAlgorithm as Algorithm;
use std::{cell::Cell, rc::Rc};

const ALGORITHMS: [Algorithm; 4] = [
    Algorithm::Ed25519,
    Algorithm::EcdsaP256,
    Algorithm::EcdsaP384,
    Algorithm::EcdsaP521,
];

#[derive(Clone)]
pub(crate) struct KeyAlgorithmPicker(Rc<Cell<Algorithm>>);

impl KeyAlgorithmPicker {
    pub(crate) fn selected(&self) -> Algorithm {
        self.0.get()
    }

    pub(crate) fn navigate(&self, key: &str) {
        let index = ALGORITHMS
            .iter()
            .position(|&a| a == self.selected())
            .unwrap_or_default();
        // Move one column or one row in the two-by-two group, wrapping at the edge.
        let next = match key {
            "left" | "right" => index ^ 1,
            "up" | "down" => index ^ 2,
            _ => return,
        };
        self.0.set(ALGORITHMS[next]);
    }
}

impl Workbench {
    pub(crate) fn show_generate_key_dialog(&mut self, cx: &mut Context<Self>) {
        let Some(manager) = self
            .dialogs
            .last()
            .and_then(|d| d.credential_manager.as_ref())
        else {
            return;
        };
        if manager.busy || manager.view != CredentialView::CreatePrivateKey {
            return;
        }
        let (algorithm, comment) = match &manager.private_key_draft {
            Some(PrivateKeyDraft::Generated { algorithm, comment }) => {
                (*algorithm, comment.clone())
            }
            Some(PrivateKeyDraft::File { .. }) => return,
            None => (Algorithm::Ed25519, String::new()),
        };
        let picker = KeyAlgorithmPicker(Rc::new(Cell::new(algorithm)));
        let mut field = Field::new("公钥注释（可选）", comment, false);
        field.placeholder = Some("例如 deploy@example.com");
        let mut dialog = Dialog::new("生成新私钥")
            .subtitle("密钥将在保存凭证时生成")
            .footer()
            .action("", "取消", |_, _, _, _| {});
        dialog.fields.push(field);
        dialog.key_algorithm = Some(picker.clone());
        self.show(
            dialog.primary_action("key", "确认配置", move |v, fields, _, cx| {
                if let Some(manager) = v
                    .dialogs
                    .last_mut()
                    .and_then(|d| d.credential_manager.as_mut())
                {
                    manager.private_key_draft = Some(PrivateKeyDraft::Generated {
                        algorithm: picker.selected(),
                        comment: fields[0].take(),
                    });
                    manager.passphrase_field.take();
                    manager.active_field = Some(0);
                    manager.feedback = None;
                    cx.notify();
                }
            }),
            cx,
        );
    }

    pub(crate) fn key_algorithm_view(
        &self,
        picker: &KeyAlgorithmPicker,
        focused: bool,
        group_index: usize,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let t = self.theme();
        let selected_ink = if t.high_contrast {
            t.selection_foreground
        } else {
            t.selection_marker
        };
        let mut group = div()
            .id("key-algorithm")
            .role(Role::RadioGroup)
            .aria_label("密钥算法")
            .flex()
            .flex_col()
            .flex_shrink_0()
            .gap(px(space::SM))
            .child(section_heading("密钥算法", t));

        for pair in ALGORITHMS.as_chunks::<2>().0 {
            let mut row = div().flex().gap(px(space::MD));
            for &algorithm in pair {
                let label = PrivateKeyDraft::algorithm_label(algorithm);
                let recommended = algorithm == Algorithm::Ed25519;
                let selected = algorithm == picker.selected();
                let radio = div()
                    .size(px(size::ICON_SM))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .border_1()
                    .border_color(rgb(if selected { selected_ink } else { t.muted }))
                    .when(selected, |d| {
                        d.child(
                            div()
                                .size(px(space::MD))
                                .rounded_full()
                                .bg(rgb(selected_ink)),
                        )
                    });
                row = row.child(
                    div()
                        .id(label)
                        .role(Role::RadioButton)
                        .aria_label(if recommended {
                            "Ed25519（推荐）"
                        } else {
                            label
                        })
                        .aria_toggled(selected.into())
                        .when(selected && focused, |d| {
                            d.aria_active_descendant().shadow(t.input_focus_shadow())
                        })
                        .h(px(size::ROW_DETAIL))
                        .flex_1()
                        .flex_shrink_0()
                        .min_w_0()
                        .px(px(space::LG))
                        .flex()
                        .items_center()
                        .gap(px(space::MD))
                        .rounded(px(radius::LG))
                        .border_1()
                        .border_color(rgb(if selected && focused {
                            t.focus
                        } else if selected && !t.high_contrast {
                            t.selection_border()
                        } else {
                            t.border
                        }))
                        .bg(rgb(t.control_bg()))
                        .when(selected, |d| d.bg(t.active_row_bg()))
                        .when(!selected, |d| {
                            d.hover(move |s| {
                                s.bg(t.row_hover_bg()).border_color(t.row_hover_border())
                            })
                        })
                        .active(|s| s.opacity(opacity::PRESSED))
                        .cursor_pointer()
                        .typo(Type::BODY_STRONG)
                        .text_color(rgb(if selected {
                            selected_ink
                        } else {
                            t.text_strong
                        }))
                        .child(radio)
                        .child(div().flex_1().min_w_0().truncate().child(label))
                        .when(recommended, |d| {
                            d.child(badge(
                                "推荐",
                                t.accent,
                                t.accent_bg,
                                t.group_heading_border(),
                            ))
                        })
                        .on_click(cx.listener(move |v, _, _, cx| {
                            if let Some(dialog) = v.dialogs.last_mut()
                                && let Some(picker) = &dialog.key_algorithm
                            {
                                picker.0.set(algorithm);
                                dialog.selected = group_index;
                                v.marked.abandon();
                                cx.notify();
                            }
                        })),
                );
            }
            group = group.child(row);
        }
        group
    }
}
