//! One target selector for terminal, files, Git and forwarding. Profiles come from
//! the active environment. A delayed directory response may only decorate its own picker.
use crate::{
    design::{Type, Typography, motion, opacity, radius, size, space},
    dialogs::{Dialog, Field},
    popover::{Popover, clamp_origin},
    ui::{icon, tip},
    workbench::Workbench,
    workspace::model,
};
use gpui::{prelude::*, *};
use qterm_core::domain::{profile::ConnectionProfile, workspace::LayoutNode};
use qterm_runtime::account::profiles::{Edit, Group};
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq)]
enum Entry {
    Local,
    Target(String),
    Group(usize),
    New,
    Manage,
    Disconnect,
    Retry,
}
struct GroupList {
    name: String,
    members: Vec<Entry>,
}

pub struct ConnectionPicker {
    token: Uuid,
    block: String,
    current: Option<String>,
    field: Field,
    groups: Vec<GroupList>,
    base: Vec<Entry>,
    profiles: Vec<(String, String)>,
    selected: usize,
    group: Option<usize>,
    child: usize,
    scroll: ScrollHandle,
    subscroll: ScrollHandle,
}

pub(crate) fn index_key(p: &ConnectionProfile) -> String {
    format!("{}\n{}\n{}", p.name(), p.host(), p.username()).to_lowercase()
}

fn build_groups(profiles: &[ConnectionProfile], groups: &[Group]) -> Vec<GroupList> {
    let mut lists: Vec<_> = groups
        .iter()
        .map(|g| GroupList {
            name: g.name.clone(),
            members: vec![],
        })
        .collect();
    lists.push(GroupList {
        name: "未分组".into(),
        members: vec![],
    });
    for p in profiles {
        let i = p
            .group_id()
            .and_then(|id| groups.iter().position(|g| g.id == id.as_str()))
            .unwrap_or(groups.len());
        lists[i].members.push(Entry::Target(p.id().as_str().into()));
    }
    lists.retain(|g| !g.members.is_empty());
    lists
}

impl ConnectionPicker {
    pub(crate) fn query(&self) -> &str {
        self.field.value()
    }
    fn rows(&self) -> Vec<Entry> {
        let q = self.field.value().trim().to_lowercase();
        if !q.is_empty() {
            return self
                .profiles
                .iter()
                .filter(|(_, s)| s.contains(&q))
                .map(|(id, _)| Entry::Target(id.clone()))
                .collect();
        }
        self.base
            .iter()
            .cloned()
            .chain((0..self.groups.len()).map(Entry::Group))
            .chain([Entry::New, Entry::Manage])
            .collect()
    }
    fn section(&self, entry: &Entry, index: usize) -> Option<&'static str> {
        if !self.query().trim().is_empty() {
            return None;
        }
        match entry {
            Entry::Target(_)
                if index == 0 || !matches!(self.base.get(index - 1), Some(Entry::Target(_))) =>
            {
                Some("最近连接")
            }
            Entry::Group(0) => Some("连接分组"),
            _ => None,
        }
    }

    fn reset(&mut self) {
        self.group = None;
        self.selected = 0;
        self.scroll.set_offset(Point::default());
    }
    pub fn insert(&mut self, text: &str) {
        self.field.insert(text);
        self.reset();
    }
    fn expand(&mut self, i: usize, group: Option<usize>) {
        self.selected = i;
        if self.group != group {
            self.group = group;
            self.child = 0;
            self.subscroll.set_offset(Point::default());
        }
    }
}

impl Workbench {
    pub fn open_picker(&mut self, cx: &mut Context<Self>) {
        if !self.can_change_target(cx) {
            return;
        }
        let node = model::block(&self.env.doc);
        let current = crate::panels::binding(node).0;
        let token = Uuid::new_v4();
        let block = self.env.active().to_owned();
        let mut base = vec![];
        if !matches!(node, LayoutNode::Network { .. }) {
            base.push(Entry::Local);
        }
        if current.is_some() {
            base.push(if self.has_live_session(&block) {
                Entry::Disconnect
            } else {
                Entry::Retry
            });
        }
        base.extend(
            self.env
                .doc
                .recent_profile_ids
                .iter()
                .filter(|id| self.env.profiles.iter().any(|p| p.id().as_str() == *id))
                .take(6)
                .cloned()
                .map(Entry::Target),
        );
        let mut menu = Popover::new(self.last_pointer).width(292.);
        menu.picker = Some(ConnectionPicker {
            token,
            block,
            current,
            field: Field::new("搜索连接", String::new(), false),
            groups: build_groups(&self.env.profiles, &[]),
            base,
            profiles: self
                .env
                .profiles
                .iter()
                .map(|p| (p.id().as_str().to_owned(), index_key(p)))
                .collect(),
            selected: 0,
            group: None,
            child: 0,
            scroll: Default::default(),
            subscroll: Default::default(),
        });
        self.open_popover(menu, cx);
        self.account_result(
            cx,
            |a| a.directory(Edit::Load),
            move |v, result, _| {
                if let Some(p) = v.popover.as_mut().and_then(|m| m.picker.as_mut())
                    && p.token == token
                    && let Ok(directory) = result
                {
                    p.groups = build_groups(&v.env.profiles, &directory.groups);
                    p.group = None;
                    p.selected = p.selected.min(p.rows().len().saturating_sub(1));
                }
            },
        );
    }

    fn pick(&mut self, entry: Entry, cx: &mut Context<Self>) {
        let Some(p) = self.popover.as_ref().and_then(|m| m.picker.as_ref()) else {
            return;
        };
        let block = p.block.clone();
        let current = p.current.clone();
        self.close_popover(cx);
        if !self.can_change_target(cx)
            || self.env.active() != block
            || current != crate::panels::binding(model::block(&self.env.doc)).0
        {
            return;
        }
        let terminal = matches!(model::block(&self.env.doc), LayoutNode::Terminal { .. });
        match entry {
            Entry::New => self.add_profile(cx),
            Entry::Manage => self.manage_profiles(cx),
            Entry::Disconnect => self.show(
                Dialog::new("断开当前连接？")
                    .description("当前面板的 SSH 会话和关联转发将结束。")
                    .footer()
                    .action("close", "取消", |_, _, _, _| {})
                    .danger_filled_action("close", "断开连接", move |v, _, _, cx| {
                        if v.env.active() == block {
                            v.cancel_connection(cx);
                        }
                    }),
                cx,
            ),
            Entry::Retry => self.restart(cx),
            Entry::Group(_) => {}
            Entry::Target(_) | Entry::Local => {
                let target = match entry {
                    Entry::Target(id) => Some(id),
                    _ => None,
                };
                if current == target {
                    if current.is_some() && !self.has_live_session(&block) {
                        self.restart(cx)
                    }
                    return;
                }
                if terminal {
                    self.with_auth(target, cx, |v, id, auth, cx| v.choose_target(id, auth, cx))
                } else {
                    self.with_auth(target, cx, move |v, id, auth, cx| {
                        v.replace_tool(block, id, auth, cx)
                    })
                }
            }
        }
    }

    pub fn picker_key(&mut self, e: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        let Some(p) = self.popover.as_mut().and_then(|m| m.picker.as_mut()) else {
            return false;
        };
        let rows = p.rows();
        let key = e.keystroke.key.as_str();
        let m = e.keystroke.modifiers;
        match key {
            "escape" if p.group.is_some() => p.group = None,
            "escape" => self.close_popover(cx),
            "left" if p.group.is_some() => p.group = None,
            "up" | "down" | "tab" => {
                let prev = key == "up" || (key == "tab" && m.shift);
                let (i, len, scroll) = match p.group {
                    Some(g) => (&mut p.child, p.groups[g].members.len(), &p.subscroll),
                    None => (&mut p.selected, rows.len(), &p.scroll),
                };
                if len > 0 {
                    *i = (*i + if prev { len - 1 } else { 1 }) % len;
                    scroll.scroll_to_item(*i);
                }
            }
            "enter" | "return" | "right" if key != "right" || p.field.value().is_empty() => {
                let row = match p.group {
                    Some(g) => p.groups[g].members.get(p.child),
                    None => rows.get(p.selected),
                }
                .cloned();
                match row {
                    Some(Entry::Group(g)) => p.expand(p.selected, Some(g)),
                    Some(item) if key != "right" => self.pick(item, cx),
                    _ => {}
                }
            }
            _ if !e.prefer_character_input && p.field.key(key, m, cx) => p.reset(),
            _ => return false,
        }
        cx.notify();
        true
    }
}

impl Workbench {
    fn picker_list(
        &self,
        p: &ConnectionPicker,
        rows: Vec<Entry>,
        sub: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = self.theme();
        let searching = !p.field.value().trim().is_empty();
        let mut list = div()
            .id(if sub { "picker-sub" } else { "picker-list" })
            .flex()
            .flex_col()
            .min_h_0()
            .flex_1()
            .p(px(5.))
            .gap(px(2.))
            .overflow_y_scroll()
            .track_scroll(if sub { &p.subscroll } else { &p.scroll });
        if rows.is_empty() {
            list = list.child(div().p_3().text_color(rgb(t.muted)).child("没有匹配的连接"));
        }
        for (i, entry) in rows.into_iter().enumerate() {
            let section = if sub { None } else { p.section(&entry, i) };
            let active = if sub { p.child == i } else { p.selected == i };
            let group = if let Entry::Group(g) = entry {
                Some(g)
            } else {
                None
            };
            let (name, label, detail, checked) = match &entry {
                Entry::Local => (
                    "terminal",
                    self.env.label(&None),
                    "系统默认 Shell".into(),
                    p.current.is_none(),
                ),
                Entry::New => ("plus", "添加 SSH 连接".into(), String::new(), false),
                Entry::Manage => ("settings", "连接管理".into(), String::new(), false),
                Entry::Disconnect => ("close", "断开当前连接".into(), String::new(), false),
                Entry::Retry => ("refresh", "重新连接".into(), String::new(), false),
                Entry::Group(g) => ("files", p.groups[*g].name.clone(), String::new(), false),
                Entry::Target(id) => {
                    let Some(profile) = self.env.profiles.iter().find(|pr| pr.id().as_str() == id)
                    else {
                        continue;
                    };
                    let endpoint = format!(
                        "{}@{}:{}",
                        profile.username(),
                        profile.host(),
                        profile.port()
                    );
                    (
                        if sub || searching {
                            "connect"
                        } else {
                            "history"
                        },
                        profile.name().into(),
                        endpoint,
                        p.current.as_ref() == Some(id),
                    )
                }
            };
            let fg = if entry == Entry::Disconnect {
                t.danger
            } else if checked {
                t.selection_marker
            } else {
                t.text
            };
            let hint = if detail.is_empty() {
                label.clone()
            } else {
                format!("{label} · {detail}")
            };
            let mut row = div()
                .id((if sub { "sub-target" } else { "target" }, i))
                .role(Role::MenuItem)
                .aria_label(hint.clone())
                .tooltip(tip(hint, t))
                .relative()
                .overflow_hidden()
                .flex()
                .items_center()
                .flex_shrink_0()
                .gap(px(space::SM))
                .h(px(if detail.is_empty() {
                    size::MENU_ROW
                } else {
                    size::MENU_ROW_DETAIL
                }))
                .pl(px(space::MD))
                .pr(px(7.))
                .rounded(px(radius::SM))
                .cursor_pointer()
                .text_color(rgb(fg))
                .typo(Type::BODY_SM.weight(FontWeight::MEDIUM))
                .when(active, |d| d.bg(t.active_row_bg()))
                .hover(move |s| s.bg(rgb(t.hover)))
                .child(icon(name, size::ICON_XS, if checked { fg } else { t.icon }))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(div().truncate().child(label))
                        .when(!detail.is_empty(), |d| {
                            d.child(
                                div()
                                    .truncate()
                                    .font_family(crate::theme::mono())
                                    .typo(Type::CAPTION)
                                    .text_color(rgb(t.muted))
                                    .child(detail),
                            )
                        }),
                )
                .when(checked, |d| d.child(icon("check", size::ICON_SM, fg)))
                .when_some(group, |d, g| {
                    d.child(
                        div()
                            .typo(Type::CAPTION)
                            .font_features(crate::theme::tabular_figures())
                            .text_color(rgb(t.dim))
                            .child(p.groups[g].members.len().to_string()),
                    )
                    .child(icon("forward", size::ICON_XS, t.muted))
                })
                .on_mouse_move(cx.listener(move |v, _, _, cx| {
                    if let Some(p) = v.popover.as_mut().and_then(|m| m.picker.as_mut()) {
                        if sub {
                            if p.child == i {
                                return;
                            }
                            p.child = i;
                        } else {
                            if p.selected == i && p.group == group {
                                return;
                            }
                            p.expand(i, group);
                        }
                        cx.notify();
                    }
                }));
            row = row.on_click(cx.listener(move |v, _, _, cx| {
                cx.stop_propagation();
                if let Some(g) = group {
                    if let Some(p) = v.popover.as_mut().and_then(|m| m.picker.as_mut()) {
                        p.expand(i, Some(g));
                        cx.notify();
                    }
                } else {
                    v.pick(entry.clone(), cx)
                }
            }));
            // A section and its first row remain one scroll target for arrow navigation.
            list = if let Some(title) = section {
                list.child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_shrink_0()
                        .child(
                            div()
                                .px(px(space::MD))
                                .h(px(18.))
                                .flex()
                                .items_center()
                                .typo(Type::MICRO)
                                .text_color(rgb(t.dim))
                                .child(title),
                        )
                        .child(row),
                )
            } else {
                list.child(row)
            };
        }
        list.into_any_element()
    }

    pub fn picker_view(
        &self,
        p: &ConnectionPicker,
        anchor: Point<Pixels>,
        viewport: Size<Pixels>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = self.theme();
        let rows = p.rows();
        let sections = rows
            .iter()
            .enumerate()
            .filter(|(i, e)| p.section(e, *i).is_some())
            .count() as f32
            * 18.;
        let row_h = |e: &Entry| {
            if matches!(e, Entry::Target(_) | Entry::Local) {
                size::MENU_ROW_DETAIL
            } else {
                size::MENU_ROW
            }
        };
        let rows_height: f32 =
            rows.iter().map(row_h).sum::<f32>() + rows.len().saturating_sub(1) as f32 * 2.;
        let height = (45. + sections + rows_height)
            .clamp(96., 480.)
            .min(f32::from(viewport.height) - 16.);
        let width = 258.;
        let pos = clamp_origin(anchor, width, height, viewport);
        let card = |x: Pixels, y: Pixels, w: f32, h: f32| {
            div()
                .absolute()
                .left(x)
                .top(y)
                .w(px(w))
                .h(px(h))
                .flex()
                .flex_col()
                .rounded(px(radius::LG))
                .bg(t.floating_bg())
                .shadow(t.tooltip_shadow())
                .border_1()
                .border_color(t.floating_border())
                .occlude()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        };
        let field = &p.field;
        let entity = cx.weak_entity();
        let range = field.range();
        let content = div()
            .flex()
            .items_center()
            .min_w_0()
            .overflow_hidden()
            .whitespace_nowrap()
            .child(
                div()
                    .min_w_0()
                    .overflow_hidden()
                    .flex()
                    .justify_end()
                    .child(field.visible(0..range.start)),
            )
            .child(
                div()
                    .bg(rgb(t.selection))
                    .child(field.visible(range.clone())),
            )
            .child(
                div()
                    .text_color(rgb(t.accent))
                    .child(self.marked.to_string()),
            )
            .child(
                canvas(
                    move |b, _, cx| {
                        let _ = entity.update(cx, |v, _| v.caret = Some(b));
                    },
                    move |b, _, w, _| w.paint_quad(fill(b, rgb(t.focus))),
                )
                .w(px(1.))
                .h(px(15.))
                .flex_shrink_0(),
            )
            .child(field.visible(range.end..field.text.len()))
            .when(field.value().is_empty() && self.marked.is_empty(), |d| {
                d.child(div().text_color(rgb(t.dim)).child("搜索名称、主机或用户名"))
            });
        let input = div()
            .id("connection-search")
            .role(Role::TextInput)
            .aria_label("搜索连接")
            .aria_value(field.value().to_owned())
            .aria_active_descendant()
            .flex()
            .items_center()
            .gap_2()
            .px(px(7.))
            .mx(px(5.))
            .mt(px(5.))
            .mb(px(2.))
            .h(px(26.))
            .flex_shrink_0()
            .bg(rgb(t.control_bg()))
            .rounded(px(radius::SM))
            .border_1()
            .border_color(rgb(t.focus))
            .shadow(t.input_focus_shadow())
            .typo(Type::BODY_SM)
            .child(icon("search", size::ICON_XS, t.muted))
            .child(content);
        let main = card(pos.x, pos.y, width, height)
            .child(input)
            .child(self.picker_list(p, rows, false, cx));
        let reduced = cx.reduce_motion();
        let enter_duration = motion::duration(motion::POPOVER, reduced);
        let top_y = pos.y;
        let mut overlay = div()
            .id("picker-overlay")
            .absolute()
            .inset_0()
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|v, _, _, cx| v.close_popover(cx)),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|v, _, _, cx| v.close_popover(cx)),
            )
            .child(main.with_animation(
                "picker-in",
                Animation::new(enter_duration).with_easing(ease_out_quint()),
                move |d, r| {
                    let lift = if reduced { 0. } else { (1. - r) * 3. };
                    d.top(top_y + px(lift))
                        .opacity(opacity::ENTER_FROM + (1. - opacity::ENTER_FROM) * r)
                },
            ));
        if let Some(group) = p.group.and_then(|i| p.groups.get(i)) {
            let count = group.members.len();
            let h =
                (count as f32 * size::MENU_ROW_DETAIL + count.saturating_sub(1) as f32 * 2. + 12.)
                    .min(360.)
                    .min(f32::from(viewport.height) - 16.);
            let right = f32::from(viewport.width - pos.x) - width - 8.;
            let left = f32::from(pos.x) - 8.;
            let w = 232f32.min(right.max(left).max(180.));
            let x = if right >= w {
                pos.x + px(width)
            } else {
                pos.x - px(w)
            };
            let base_height: f32 = p.base.iter().map(|e| row_h(e) + 2.).sum();
            let side = clamp_origin(
                point(
                    x,
                    pos.y
                        + px(38.
                            + sections
                            + base_height
                            + p.group.unwrap_or(0) as f32 * (size::MENU_ROW + 2.))
                        + p.scroll.offset().y,
                ),
                w,
                h,
                viewport,
            );
            overlay = overlay.child(card(side.x, side.y, w, h).child(self.picker_list(
                p,
                group.members.clone(),
                true,
                cx,
            )));
        }
        overlay.into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{ConnectionPicker, Entry, Field, GroupList, Uuid};
    #[test]
    fn typing_filters_targets_and_resets_submenu_and_selection() {
        let mut picker = ConnectionPicker {
            token: Uuid::nil(),
            block: "block".into(),
            current: None,
            field: Field::new("", String::new(), false),
            groups: vec![GroupList {
                name: "研发".into(),
                members: vec![Entry::Target("dev".into())],
            }],
            base: vec![Entry::Local, Entry::Target("dev".into())],
            profiles: vec![
                ("dev".into(), "开发机\n10.0.0.1\nadmin".into()),
                ("prod".into(), "生产\n10.0.0.2\nops".into()),
            ],
            selected: 2,
            group: Some(0),
            child: 0,
            scroll: Default::default(),
            subscroll: Default::default(),
        };
        assert_eq!(picker.rows()[2], Entry::Group(0));
        assert_eq!(picker.section(&picker.rows()[1], 1), Some("最近连接"));
        assert_eq!(picker.section(&picker.rows()[2], 2), Some("连接分组"));
        for term in ["开发", "0.0.1", "AdMin"] {
            picker.field.take();
            picker.insert(term);
            assert_eq!(picker.rows(), vec![Entry::Target("dev".into())]);
            assert_eq!(picker.selected, 0);
            assert!(picker.group.is_none());
        }
        picker.insert("xx");
        assert!(picker.rows().is_empty());
    }
}
