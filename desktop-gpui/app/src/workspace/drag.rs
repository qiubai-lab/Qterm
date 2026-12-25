use crate::{theme::Theme, workbench::Workbench, workspace::model::Action};
use gpui::{prelude::*, *};
use qterm_core::domain::workspace::SplitDirection;
use std::{cell::Cell, rc::Rc};
use uuid::Uuid;

#[derive(Clone)]
pub struct Item {
    pub env: Uuid,
    pub id: String,
    pub tab: bool,
    pub label: String,
    pub theme: Theme,
}
impl Render for Item {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .max_w(px(180.))
            .h(px(28.))
            .px(px(10.))
            .flex()
            .items_center()
            .gap(px(6.))
            .bg(self.theme.floating_bg())
            .border_1()
            .border_color(self.theme.floating_border())
            .shadow(self.theme.floating_shadow())
            .text_color(rgb(self.theme.text_strong))
            .text_size(px(11.))
            .font_weight(FontWeight::SEMIBOLD)
            .rounded(px(7.))
            .opacity(0.94)
            .child(crate::ui::icon(
                if self.tab { "workspace" } else { "terminal" },
                12.,
                self.theme.accent,
            ))
            .child(div().min_w_0().truncate().child(self.label.clone()))
    }
}
impl Workbench {
    pub fn drag(&self, id: &str, label: &str, tab: bool) -> Item {
        Item {
            env: self.env.id,
            id: id.to_owned(),
            label: label.to_owned(),
            tab,
            theme: self.theme(),
        }
    }

    fn accepts(&self, item: &Item, target: &str) -> bool {
        !self.env.locked && self.dialogs.is_empty() && item.env == self.env.id && item.id != target
    }

    pub fn drop_tab(&mut self, item: &Item, target: &str, cx: &mut Context<Self>) {
        if !self.accepts(item, target) {
            return;
        }
        let from = item.id.clone();
        let to = target.to_owned();
        let action = if item.tab {
            Action::Reorder(from, to)
        } else {
            Action::MoveToTab {
                block: from,
                tab: to,
            }
        };
        self.change(action, cx);
        cx.stop_propagation();
    }

    pub fn drop_panel(&self, target: &str, body: AnyElement, cx: &mut Context<Self>) -> AnyElement {
        let measured = Rc::new(Cell::new(Bounds::<Pixels>::default()));
        let bounds = measured.clone();
        let record_bounds = self.focus_ring.recorder(target);
        let hovered = Rc::new(Cell::new(false));
        let paint = hovered.clone();
        let target = target.to_owned();
        let hover_id = target.clone();
        let env = self.env.id;
        let enabled = !self.env.locked && self.dialogs.is_empty();
        let accent = self.theme().focus;
        div()
            .relative()
            .size_full()
            .drag_over::<Item>(move |style, item, _, _| {
                hovered.set(enabled && !item.tab && item.env == env && item.id != hover_id);
                style
            })
            .on_drop(cx.listener(move |v, item: &Item, w, cx| {
                if item.tab || !v.accepts(item, &target) {
                    return;
                }
                if let Some(zone) = Zone::hit(bounds.get(), w.mouse_position()) {
                    v.change(zone.action(item.id.clone(), target.clone()), cx);
                    cx.stop_propagation();
                }
            }))
            .child(body)
            .child(
                canvas(
                    move |b, _, _| {
                        measured.set(b);
                        record_bounds(b);
                    },
                    move |b, _, w, cx| {
                        if paint.replace(false)
                            && cx.has_active_drag()
                            && let Some(zone) = Zone::hit(b, w.mouse_position())
                        {
                            let rect = zone.preview(b);
                            w.paint_quad(fill(rect, rgba((accent << 8) | 0x26)));
                            w.paint_quad(outline(rect, rgb(accent), BorderStyle::Solid));
                        }
                    },
                )
                .absolute()
                .inset_0(),
            )
            .into_any_element()
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(test, derive(serde::Deserialize), serde(rename_all = "lowercase"))]
pub(super) enum Zone {
    Left,
    Right,
    Top,
    Bottom,
    Center,
}

impl Zone {
    fn hit(b: Bounds<Pixels>, mouse: Point<Pixels>) -> Option<Self> {
        if !b.contains(&mouse) || b.size.width <= px(0.) || b.size.height <= px(0.) {
            return None;
        }
        let pos = mouse - b.origin;
        let (x, y) = (pos.x / b.size.width, pos.y / b.size.height);
        Some(if x < 0.25 {
            Self::Left
        } else if x > 0.75 {
            Self::Right
        } else if y < 0.25 {
            Self::Top
        } else if y > 0.75 {
            Self::Bottom
        } else {
            Self::Center
        })
    }

    pub(super) fn action(self, block: String, onto: String) -> Action {
        let direction = match self {
            Self::Center => return Action::Swap(block, onto),
            Self::Left | Self::Right => SplitDirection::Horizontal,
            Self::Top | Self::Bottom => SplitDirection::Vertical,
        };
        Action::Move {
            block,
            onto,
            direction,
            before: matches!(self, Self::Top | Self::Left),
        }
    }

    fn preview(self, mut rect: Bounds<Pixels>) -> Bounds<Pixels> {
        match self {
            Self::Left | Self::Right => {
                rect.size.width /= 2.;
                if self == Self::Right {
                    rect.origin.x += rect.size.width;
                }
            }
            Self::Top | Self::Bottom => {
                rect.size.height /= 2.;
                if self == Self::Bottom {
                    rect.origin.y += rect.size.height;
                }
            }
            Self::Center => {}
        }
        rect
    }
}

#[cfg(test)]
mod tests {
    use super::Zone;
    use gpui::{Bounds, Point, point, px, size};
    #[test]
    fn preview_and_drop_share_the_quarter_width_edges_and_the_center() {
        let rect = Bounds::new(point(px(50.), px(80.)), size(px(400.), px(200.)));
        for (x, y, zone, w, h) in [
            (60., 84., Zone::Left, 200., 200.),
            (449., 90., Zone::Right, 200., 200.),
            (250., 120., Zone::Top, 400., 100.),
            (250., 251., Zone::Bottom, 400., 100.),
            (150., 230., Zone::Center, 400., 200.),
            (350., 130., Zone::Center, 400., 200.),
        ] {
            let mouse = point(px(x), px(y));
            assert_eq!(Zone::hit(rect, mouse), Some(zone));
            let preview = zone.preview(rect);
            assert!(preview.contains(&mouse));
            assert_eq!(preview.size, size(px(w), px(h)));
        }
        assert_eq!(Zone::hit(rect, point(px(49.), px(81.))), None);
        assert_eq!(Zone::hit(Bounds::default(), Point::default()), None);
    }
}
