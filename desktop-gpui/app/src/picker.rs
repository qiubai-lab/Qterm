//! Shared connection selector for workspace blocks and SSH jump hosts.
//! A delayed directory response may only decorate its own block picker.
use crate::{
    design::{Type, Typography, radius, size, space},
    dialogs::{Dialog, Field},
    popover::{Popover, clamp_origin},
    profiles::manager::{ConnectionEditor, EditorTab},
    ui::{HoverTipExt, icon, transition},
    workbench::Workbench,
    workspace::model,
};
use gpui::{prelude::*, *};
use qterm_core::domain::{
    profile::{ConnectionProfile, ProfileId},
    workspace::LayoutNode,
};
use qterm_runtime::account::profiles::{Edit, Group};
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq)]
enum Entry {
    Local,
    Direct,
    Target(ProfileId),
    Group(usize),
    New,
    Manage,
    Retry,
}

pub struct HostInfoDialog {
    pub block_id: String,
    pub name: String,
    pub username: String,
    pub host: String,
    pub port: u16,
    pub can_disconnect: bool,
    pub copied_field: Option<&'static str>,
    pub origin: Point<Pixels>,
    pub open_above: bool,
}
struct GroupList {
    name: String,
    members: Vec<Entry>,
}

enum Destination {
    Block {
        block: String,
        token: Uuid,
    },
    Jump {
        instance: Uuid,
        editing_id: Option<String>,
        row: usize,
    },
}

pub struct ConnectionPicker {
    destination: Destination,
    current: Option<String>,
    field: Field,
    groups: Vec<GroupList>,
    base: Vec<Entry>,
    profiles: Vec<(ProfileId, String)>,
    selected: usize,
    group: Option<usize>,
    child: usize,
    scroll: ScrollHandle,
    subscroll: ScrollHandle,
    submenu: transition::Switch<usize>,
}

pub(crate) fn index_key(p: &ConnectionProfile) -> String {
    format!("{}\n{}\n{}", p.name(), p.host(), p.username()).to_lowercase()
}

fn build_groups<'a>(
    profiles: impl IntoIterator<Item = &'a ConnectionProfile>,
    groups: &[Group],
) -> Vec<GroupList> {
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
        lists[i].members.push(Entry::Target(p.id().clone()));
    }
    lists.retain(|g| !g.members.is_empty());
    lists
}

impl ConnectionPicker {
    fn new<'a>(
        destination: Destination,
        current: Option<String>,
        mut base: Vec<Entry>,
        profiles: impl Iterator<Item = &'a ConnectionProfile> + Clone,
        groups: &[Group],
        recent: &[String],
    ) -> Self {
        let groups = build_groups(profiles.clone(), groups);
        let profiles: Vec<_> = profiles.map(|p| (p.id().clone(), index_key(p))).collect();
        base.extend(
            recent
                .iter()
                .filter_map(|id| profiles.iter().find(|(pid, _)| pid.as_str() == id))
                .take(6)
                .map(|(id, _)| Entry::Target(id.clone())),
        );
        Self {
            destination,
            current,
            field: Field::new("搜索连接", String::new(), false),
            groups,
            base,
            profiles,
            selected: 0,
            group: None,
            child: 0,
            scroll: Default::default(),
            subscroll: Default::default(),
            submenu: Default::default(),
        }
    }

    pub(crate) fn for_jump(
        editor: &ConnectionEditor,
        row: usize,
        remote: bool,
        recent: &[String],
    ) -> Option<Self> {
        let current = editor
            .jump_rows
            .get(row)?
            .as_ref()
            .map(|id| id.as_str().to_owned());
        let candidates = editor.jump_candidates_for(row, remote);
        Some(Self::new(
            Destination::Jump {
                instance: editor.instance,
                editing_id: editor.editing_id.clone(),
                row,
            },
            current,
            vec![Entry::Direct],
            candidates
                .iter()
                .filter_map(|(profile, check)| check.is_ok().then_some(*profile)),
            &editor.directory.groups,
            recent,
        ))
    }

    fn apply_jump(&self, editor: &mut ConnectionEditor, entry: Entry) {
        let Destination::Jump {
            instance,
            editing_id,
            row,
        } = &self.destination
        else {
            return;
        };
        if editor.instance != *instance
            || editor.editing_id != *editing_id
            || editor.tab != EditorTab::Jump
        {
            return;
        }
        let Some(slot) = editor.jump_rows.get_mut(*row) else {
            return;
        };
        match entry {
            Entry::Target(id) => *slot = Some(id),
            Entry::Direct => {
                *slot = None;
                editor.jump_rows.truncate(*row + 1);
            }
            _ => {}
        }
    }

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
        let mut rows = self.base.clone();
        rows.extend((0..self.groups.len()).map(Entry::Group));
        if matches!(self.destination, Destination::Block { .. }) {
            rows.extend([Entry::New, Entry::Manage]);
        }
        rows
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
        if current.is_some() && !self.has_live_session(&block) {
            base.push(Entry::Retry);
        }
        let anchor = if self.owner.is_some() {
            point(
                px(size::FLOAT_HEADER_INSET),
                px(size::FLOAT_HEADER_HEIGHT + space::XS),
            )
        } else {
            self.last_pointer
        };
        let mut menu = Popover::new(anchor);
        menu.picker = Some(ConnectionPicker::new(
            Destination::Block { block, token },
            current,
            base,
            self.env.profiles.iter(),
            &[],
            &self.env.doc.recent_profile_ids,
        ));
        self.open_popover(menu, cx);
        self.account_result(
            cx,
            |a| a.directory(Edit::Load),
            move |v, result, _| {
                if let Some(p) = v.popover.as_mut().and_then(|m| m.picker.as_mut())
                    && let Destination::Block { token: active, .. } = p.destination
                    && active == token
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
        let Destination::Block { block, .. } = &p.destination else {
            if let Some(editor) = self
                .dialogs
                .last_mut()
                .and_then(|d| d.connection_editor.as_mut())
            {
                p.apply_jump(editor, entry);
            }
            self.close_popover(cx);
            return;
        };
        let block = block.clone();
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
            Entry::New | Entry::Manage => self.picker_editor(entry == Entry::New, cx),
            Entry::Retry => self.restart(cx),
            Entry::Group(_) | Entry::Direct => {}
            Entry::Target(_) | Entry::Local => {
                let target = match entry {
                    Entry::Target(id) => Some(id.as_str().to_owned()),
                    _ => None,
                };
                if current == target {
                    if (terminal || current.is_some()) && !self.has_live_session(&block) {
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

    // The two-column editor needs the main window. Keep the selector in
    // the small window and route management to the correct account.
    fn picker_editor(&mut self, create: bool, cx: &mut Context<Self>) {
        let edit = if create {
            Self::add_profile
        } else {
            Self::manage_profiles
        };
        let Some(owner) = self.owner else {
            return edit(self, cx);
        };
        let env = self.env.id;
        cx.defer(move |cx| {
            let _ = owner.update(cx, |main, window, cx| {
                window.activate_window();
                if !main.workspace_menu_enabled() {
                    main.message("请先完成主窗口中的操作", cx);
                    return;
                }
                main.switch(env, cx);
                if main.env.id == env && !main.env.locked {
                    edit(main, cx);
                }
            });
        });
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
        let profiles = match p.destination {
            Destination::Block { .. } => self.env.profiles.as_slice(),
            Destination::Jump { .. } => self
                .dialogs
                .last()
                .and_then(|d| d.connection_editor.as_ref())
                .map_or(&[][..], |editor| editor.directory.profiles.as_slice()),
        };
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
                Entry::Direct => (
                    "computer",
                    "直接连接".into(),
                    "不使用中间节点".into(),
                    p.current.is_none(),
                ),
                Entry::New => ("plus", "添加 SSH 连接".into(), String::new(), false),
                Entry::Manage => ("settings", "连接管理".into(), String::new(), false),
                Entry::Retry => ("refresh", "重新连接".into(), String::new(), false),
                Entry::Group(g) => ("files", p.groups[*g].name.clone(), String::new(), false),
                Entry::Target(id) => {
                    let Some(profile) = profiles.iter().find(|pr| pr.id() == id) else {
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
                        p.current.as_deref() == Some(id.as_str()),
                    )
                }
            };
            let ink = |color| {
                if active && t.high_contrast {
                    t.selection_foreground
                } else {
                    color
                }
            };
            let fg = ink(if checked {
                t.selection_marker
            } else if active {
                t.text_strong
            } else {
                t.text
            });
            let icon_color = ink(if checked || active {
                t.selection_marker
            } else {
                t.icon
            });
            let hint = if detail.is_empty() {
                label.clone()
            } else {
                format!("{label} · {detail}")
            };
            let mut row = div()
                .id((if sub { "sub-target" } else { "target" }, i))
                .role(Role::MenuItem)
                .aria_label(hint)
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
                .border_1()
                .border_color(if active {
                    t.active_row_border().into()
                } else {
                    transparent_black()
                })
                .cursor_pointer()
                .text_color(rgb(fg))
                .typo(Type::BODY_SM.weight(FontWeight::MEDIUM))
                .when(active, |d| {
                    d.bg(t.active_row_bg()).child(
                        div()
                            .absolute()
                            .left_0()
                            .top(px(5.))
                            .bottom(px(5.))
                            .w(px(2.))
                            .rounded_r(px(2.))
                            .bg(rgb(ink(t.selection_marker))),
                    )
                })
                .hover(move |s| {
                    if active {
                        s.bg(t.active_row_bg()).border_color(t.active_row_border())
                    } else {
                        s.bg(t.row_hover_bg()).border_color(t.row_hover_border())
                    }
                })
                .child(icon(name, size::ICON_XS, icon_color))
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
                                    .text_color(rgb(ink(t.muted)))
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
                            .text_color(rgb(ink(t.dim)))
                            .child(p.groups[g].members.len().to_string()),
                    )
                    .child(icon("forward", size::ICON_XS, ink(t.muted)))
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
        offset: f32,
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
            if matches!(e, Entry::Target(_) | Entry::Local | Entry::Direct) {
                size::MENU_ROW_DETAIL
            } else {
                size::MENU_ROW
            }
        };
        let rows_height: f32 =
            rows.iter().map(row_h).sum::<f32>() + rows.len().saturating_sub(1) as f32 * 2.;
        let desired_height = (45. + sections + rows_height)
            .clamp(96., 480.)
            .min(f32::from(viewport.height) - 16.);
        let width = 258.;
        let gutter = 8.;
        let vw = f32::from(viewport.width).max(width + gutter * 2.);
        let vh = f32::from(viewport.height).max(96. + gutter * 2.);
        let x = f32::from(anchor.x).min(vw - width - gutter).max(gutter);
        let space_below = (vh - f32::from(anchor.y) - gutter).max(0.);
        let above_edge = (f32::from(anchor.y) - 26.).max(gutter);
        let space_above = (above_edge - gutter).max(0.);
        let open_above = desired_height > space_below && space_above > space_below;
        let height = if open_above {
            desired_height.min(space_above.max(96.))
        } else {
            desired_height.min(space_below.max(96.))
        };
        let y = if open_above {
            (above_edge - height).max(gutter)
        } else {
            f32::from(anchor.y).min(vh - height - gutter).max(gutter)
        };
        let pos = point(px(x), px(y + if open_above { offset } else { -offset }));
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
        let mut line = self.field_line(field, true);
        line.placeholder = "搜索名称、主机或用户名";
        line.caret_color = t.focus;
        let content = line.render(cx);
        let input = div()
            .id("connection-search")
            .role(Role::TextInput)
            .aria_label(match p.destination {
                Destination::Block { .. } => field.label.clone(),
                Destination::Jump { row, .. } => format!("搜索连接，选择跃点 {}", row + 1),
            })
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
            .cursor_text()
            .child(content)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|v, e, _, cx| {
                    v.press_field(
                        e,
                        |v| Some(&mut v.popover.as_mut()?.picker.as_mut()?.field),
                        cx,
                    );
                    cx.stop_propagation();
                }),
            );
        let main = card(pos.x, pos.y, width, height)
            .child(input)
            .child(self.picker_list(p, rows, false, cx));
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
            .child(main);
        for (index, frame) in p
            .submenu
            .layers(p.group, transition::DRAWER, cx.reduce_motion())
        {
            let Some(group) = p.groups.get(index) else {
                continue;
            };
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
                        + px(38. + sections + base_height + index as f32 * (size::MENU_ROW + 2.))
                        + p.scroll.offset().y,
                ),
                w,
                h,
                viewport,
            );
            let offset = if right >= w {
                -frame.offset
            } else {
                frame.offset
            };
            let submenu = card(side.x + px(offset), side.y, w, h)
                .id(("picker-group", index))
                .child(self.picker_list(p, group.members.clone(), true, cx));
            overlay = overlay.child(frame.apply(submenu));
        }
        overlay.into_any_element()
    }

    pub(crate) fn open_host_info(
        &mut self,
        block_id: String,
        profile_id: String,
        anchor: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.change(model::Action::Focus(block_id.clone()), cx);
        let Some(profile) = self
            .env
            .profiles
            .iter()
            .find(|p| p.id().as_str() == profile_id)
        else {
            return;
        };
        let can_disconnect = self.has_live_session(&block_id);
        let bounds = self.content_bounds(window);
        let anchor = anchor - bounds.origin;
        let viewport = bounds.size;
        let card_w = size::HOST_INFO_WIDTH;
        let card_h = size::HOST_INFO_HEIGHT;
        let gutter = space::MD;
        let vh = f32::from(viewport.height);
        let below_y = if self.owner.is_some() {
            size::FLOAT_HEADER_HEIGHT + space::XS
        } else {
            f32::from(anchor.y) + space::MD
        };
        let above_edge = (f32::from(anchor.y) - 22.).max(gutter);
        let open_above = below_y + card_h > vh - gutter && above_edge - card_h >= gutter;
        let target_y = if open_above {
            above_edge - card_h
        } else {
            below_y
        };
        let origin = clamp_origin(
            point(anchor.x - px(24.), px(target_y)),
            card_w,
            card_h,
            viewport,
        );
        let dialog = Dialog::new(profile.name()).host_info_dialog(HostInfoDialog {
            block_id,
            name: profile.name().to_owned(),
            username: profile.username().to_owned(),
            host: profile.host().to_owned(),
            port: profile.port(),
            can_disconnect,
            copied_field: None,
            origin,
            open_above,
        });
        self.show(dialog, cx);
    }

    pub(crate) fn confirm_disconnect_block(&mut self, block_id: String, cx: &mut Context<Self>) {
        self.show(
            Dialog::new("断开当前连接？")
                .description("当前面板的 SSH 会话和关联转发将结束。")
                .footer()
                .action("close", "取消", |_, _, _, _| {})
                .danger_filled_action("disconnect", "断开连接", move |v, _, _, cx| {
                    if v.env.active() == block_id {
                        v.cancel_connection(cx);
                    }
                }),
            cx,
        );
    }

    pub(crate) fn host_info_dialog_view(
        &self,
        info: &HostInfoDialog,
        viewport: Size<Pixels>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = self.theme();
        let width = size::HOST_INFO_WIDTH.min(f32::from(viewport.width) - 2. * space::MD);
        let height = size::HOST_INFO_HEIGHT.min(f32::from(viewport.height) - 2. * space::MD);
        let compact = height < size::HOST_INFO_HEIGHT;
        let origin = clamp_origin(info.origin, width, height, viewport);
        let endpoint = format!("{}@{}:{}", info.username, info.host, info.port);
        let rows: [(&'static str, &'static str, String, bool); 4] = [
            ("username", "用户名", info.username.clone(), false),
            ("host", "主机", info.host.clone(), false),
            ("port", "端口", info.port.to_string(), false),
            ("endpoint", "完整地址", endpoint, true),
        ];

        let mut details = div()
            .id("host-info-details")
            .min_h_0()
            .mx(px(space::LG))
            .mt(px(if compact { space::XXS } else { space::MD + 2. }))
            .mb(px(if compact { space::XXS } else { space::MD }))
            .rounded(px(radius::MD))
            .bg(rgb(t.raised))
            .border_1()
            .border_color(rgb(t.subtle))
            .overflow_x_hidden()
            .overflow_y_scroll()
            .flex()
            .flex_col();

        for (idx, (field_key, label, value, highlight)) in rows.into_iter().enumerate() {
            let copied = info.copied_field == Some(field_key);
            let copy_val = value.clone();
            details = details.child(
                div()
                    .h(px(if compact {
                        size::CONTROL_SM
                    } else {
                        size::CONTROL_LG
                    }))
                    .flex_shrink_0()
                    .px(px(space::MD + 2.))
                    .flex()
                    .items_center()
                    .gap(px(space::MD))
                    .when(idx > 0, |d| d.border_t_1().border_color(rgb(t.subtle)))
                    .child(
                        div()
                            .w(px(54.))
                            .flex_shrink_0()
                            .typo(Type::CAPTION)
                            .text_color(rgb(t.dim))
                            .child(label),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .font_family(crate::theme::mono())
                            .typo(Type::BODY_SM.weight(FontWeight::SEMIBOLD))
                            .text_color(rgb(if highlight {
                                t.block_active_endpoint_text
                            } else {
                                t.text_strong
                            }))
                            .child(value),
                    )
                    .child(
                        div()
                            .id(SharedString::from(format!("host-copy-{field_key}")))
                            .role(Role::Button)
                            .aria_label(format!("复制{label}"))
                            .hover_tip(
                                if copied {
                                    format!("已复制{label}")
                                } else {
                                    format!("复制{label}")
                                },
                                t,
                            )
                            .size(px(22.))
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(radius::SM))
                            .border_1()
                            .border_color(if copied {
                                rgb(t.accent).into()
                            } else {
                                transparent_black()
                            })
                            .when(copied, |d| d.bg(rgb(t.accent_bg)))
                            .cursor_pointer()
                            .hover(move |s| s.bg(rgb(t.hover)).border_color(rgb(t.border)))
                            .child(icon(
                                if copied { "check" } else { "copy" },
                                size::ICON_XS,
                                if copied { t.accent } else { t.muted },
                            ))
                            .on_click(cx.listener(move |v, _, _, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(copy_val.clone()));
                                if let Some(h) = v
                                    .dialogs
                                    .last_mut()
                                    .and_then(|d| d.host_info_dialog.as_mut())
                                {
                                    h.copied_field = Some(field_key);
                                }
                                cx.notify();
                            })),
                    ),
            );
        }

        let status_copy = match info.copied_field {
            Some("username") => "已复制用户名",
            Some("host") => "主机地址已复制",
            Some("port") => "已复制端口",
            Some("endpoint") => "已复制完整地址",
            _ => "复制纯主机/IP",
        };
        let host_to_copy = info.host.clone();
        let block_id = info.block_id.clone();

        let header = div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_between()
            .gap(px(space::MD))
            .px(px(space::LG))
            .py(px(if compact { space::XXS } else { space::MD + 2. }))
            .rounded_t(px(radius::XL - 1.))
            .bg(t.dialog_header_bg(false))
            .border_b_1()
            .border_color(rgb(t.subtle))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(space::MD))
                    .min_w_0()
                    .flex_1()
                    .child(
                        div()
                            .size(px(if compact {
                                size::CONTROL_XS + space::XXS
                            } else {
                                size::CONTROL_MD
                            }))
                            .flex_shrink_0()
                            .rounded(px(radius::MD))
                            .bg(rgb(t.accent_bg))
                            .border_1()
                            .border_color(rgb(t.group_heading_border()))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(icon("computer", size::ICON_SM, t.accent)),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .min_w_0()
                            .gap(px(1.))
                            .child(
                                div()
                                    .typo(Type::TITLE_SM)
                                    .text_color(rgb(t.text_strong))
                                    .truncate()
                                    .child(info.name.clone()),
                            )
                            .when(!compact, |col| {
                                col.child(
                                    div()
                                        .typo(Type::CAPTION)
                                        .text_color(rgb(t.dim))
                                        .child("目标主机概要"),
                                )
                            }),
                    ),
            )
            .child(
                div()
                    .id("host-info-close")
                    .role(Role::Button)
                    .aria_label("关闭")
                    .size(px(22.))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(radius::SM))
                    .border_1()
                    .border_color(transparent_black())
                    .cursor_pointer()
                    .hover(move |s| s.bg(rgb(t.hover)).border_color(rgb(t.border)))
                    .child(icon("close", size::ICON_XS, t.muted))
                    .on_click(cx.listener(|v, _, w, cx| v.dismiss(w, cx))),
            );

        let footer = div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_between()
            .gap(px(space::MD))
            .px(px(space::LG))
            .pb(px(if compact { space::XS } else { space::LG }))
            .pt(px(2.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .typo(Type::CAPTION)
                    .text_color(rgb(if info.copied_field.is_some() {
                        t.accent
                    } else {
                        t.dim
                    }))
                    .child(status_copy),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .gap(px(space::SM))
                    .when(info.can_disconnect, |d| {
                        d.child(
                            crate::ui::action_button(
                                "host-info-disconnect",
                                "disconnect",
                                "断开连接",
                                crate::ui::ButtonTone::Danger,
                                t,
                                false,
                            )
                            .h(px(26.))
                            .px(px(8.))
                            .typo(Type::CAPTION.weight(FontWeight::MEDIUM))
                            .on_click(cx.listener(
                                move |v, _, w, cx| {
                                    v.dismiss(w, cx);
                                    v.confirm_disconnect_block(block_id.clone(), cx);
                                },
                            )),
                        )
                    })
                    .child(
                        crate::ui::action_button(
                            "host-info-copy-host",
                            if info.copied_field == Some("host") {
                                "check"
                            } else {
                                "copy"
                            },
                            if info.copied_field == Some("host") {
                                "已复制"
                            } else {
                                "复制主机地址"
                            },
                            crate::ui::ButtonTone::Primary,
                            t,
                            false,
                        )
                        .h(px(26.))
                        .px(px(10.))
                        .typo(Type::CAPTION.weight(FontWeight::SEMIBOLD))
                        .on_click(cx.listener(move |v, _, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(host_to_copy.clone()));
                            if let Some(h) = v
                                .dialogs
                                .last_mut()
                                .and_then(|d| d.host_info_dialog.as_mut())
                            {
                                h.copied_field = Some("host");
                            }
                            cx.notify();
                        })),
                    ),
            );

        let card = div()
            .id("host-info-card")
            .role(Role::Dialog)
            .aria_label(format!("{} 目标主机概要", info.name))
            .w(px(width))
            .max_h(px(height))
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded(px(radius::XL))
            .bg(t.floating_bg())
            .border_1()
            .border_color(t.floating_border())
            .shadow(t.floating_shadow())
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(header)
            .child(details)
            .child(footer);

        div()
            .id("host-info-backdrop")
            .absolute()
            .inset_0()
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|v, _, w, cx| v.dismiss(w, cx)),
            )
            .child(div().absolute().left(origin.x).top(origin.y).child(card))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{ConnectionEditor, ConnectionPicker, Destination, EditorTab, Entry, Group, Uuid};
    use qterm_core::domain::{
        credential::CredentialId,
        profile::{AuthPreference as Auth, ConnectionProfile, ProfileGroupId, ProfileId},
    };
    use qterm_runtime::account::profiles::Directory;
    use std::rc::Rc;

    fn id(value: &str) -> ProfileId {
        ProfileId::parse(value).unwrap()
    }

    fn profile(name: &str, auth: Auth, group: Option<&str>) -> ConnectionProfile {
        ConnectionProfile::new(
            id(name),
            name,
            format!("{name}.test"),
            22,
            "ops",
            auth,
            None,
        )
        .unwrap()
        .with_group_id(group.map(|g| ProfileGroupId::parse(g).unwrap()))
    }

    #[test]
    fn typing_filters_targets_and_resets_submenu_and_selection() {
        let profiles = [
            ConnectionProfile::new(
                id("dev"),
                "开发机",
                "10.0.0.1",
                22,
                "admin",
                Auth::SshAgent,
                None,
            )
            .unwrap(),
            profile("prod", Auth::SshAgent, None),
        ];
        let mut picker = ConnectionPicker::new(
            Destination::Block {
                block: "block".into(),
                token: Uuid::nil(),
            },
            None,
            vec![Entry::Local],
            profiles.iter(),
            &[],
            &["dev".into()],
        );
        assert_eq!(
            picker.rows(),
            [
                Entry::Local,
                Entry::Target(id("dev")),
                Entry::Group(0),
                Entry::New,
                Entry::Manage,
            ]
        );
        picker.expand(2, Some(0));
        assert_eq!(picker.section(&picker.rows()[1], 1), Some("最近连接"));
        assert_eq!(picker.section(&picker.rows()[2], 2), Some("连接分组"));
        for term in ["开发", "0.0.1", "AdMin"] {
            picker.field.take();
            picker.insert(term);
            assert_eq!(picker.rows(), [Entry::Target(id("dev"))]);
            assert_eq!(picker.selected, 0);
            assert!(picker.group.is_none());
        }
        picker.insert("xx");
        assert!(picker.rows().is_empty());
    }

    #[test]
    fn jump_groups_recents_and_search_only_include_eligible_profiles() {
        let dir = Rc::new(Directory {
            profiles: vec![
                profile("target", Auth::SshAgent, None),
                profile("used", Auth::SshAgent, Some("lab")),
                profile("manual", Auth::Manual, Some("empty")),
                profile("unbound", Auth::Password, None),
                profile("agent", Auth::SshAgent, Some("lab")),
                profile("saved", Auth::PrivateKey, None)
                    .with_credential_id(Some(CredentialId::parse("key").unwrap())),
            ],
            groups: vec![
                Group {
                    id: "empty".into(),
                    name: "不可用".into(),
                },
                Group {
                    id: "lab".into(),
                    name: "实验室".into(),
                },
            ],
            credentials: None,
        });
        let recent = ["target", "used", "manual", "unbound", "saved", "agent"].map(str::to_owned);
        let mut editor = ConnectionEditor::open(dir, Some("target"));
        editor.jump_rows = vec![Some(id("used")), Some(id("agent"))];
        let mut picker = ConnectionPicker::for_jump(&editor, 1, false, &recent).unwrap();
        assert_eq!(picker.current.as_deref(), Some("agent"));
        assert_eq!(
            picker.rows(),
            [
                Entry::Direct,
                Entry::Target(id("saved")),
                Entry::Target(id("agent")),
                Entry::Group(0),
                Entry::Group(1),
            ]
        );
        assert_eq!(picker.groups[0].name, "实验室");
        assert_eq!(picker.groups[0].members, [Entry::Target(id("agent"))]);
        assert_eq!(picker.groups[1].name, "未分组");
        assert_eq!(picker.groups[1].members, [Entry::Target(id("saved"))]);
        picker.insert("ops");
        assert_eq!(
            picker.rows(),
            [Entry::Target(id("agent")), Entry::Target(id("saved"))]
        );

        let mut remote = ConnectionPicker::for_jump(&editor, 1, true, &recent).unwrap();
        assert_eq!(
            remote.rows(),
            [Entry::Direct, Entry::Target(id("saved")), Entry::Group(0)]
        );
        assert_eq!(remote.groups[0].name, "未分组");
        remote.insert("agent");
        assert!(remote.rows().is_empty());
    }

    #[test]
    fn jump_selection_only_changes_the_open_editor_and_direct_truncates_the_route() {
        let dir = Rc::new(Directory {
            profiles: vec![
                profile("first", Auth::SshAgent, None),
                profile("second", Auth::SshAgent, None),
                profile("third", Auth::SshAgent, None),
            ],
            groups: vec![],
            credentials: None,
        });
        let mut editor = ConnectionEditor::open_new(dir.clone());
        editor.select_tab(EditorTab::Jump);
        editor.jump_rows = vec![Some(id("first")), None, Some(id("third"))];
        let picker = ConnectionPicker::for_jump(&editor, 1, false, &[]).unwrap();
        picker.apply_jump(&mut editor, picker.groups[0].members[0].clone());
        assert_eq!(
            editor.to_input().jump_profile_ids,
            ["first", "second", "third"]
        );

        let picker = ConnectionPicker::for_jump(&editor, 1, false, &[]).unwrap();
        let mut other = ConnectionEditor::open_new(dir);
        other.select_tab(EditorTab::Jump);
        other.jump_rows = editor.jump_rows.clone();
        picker.apply_jump(&mut other, Entry::Direct);
        assert_eq!(other.jump_rows, editor.jump_rows);
        picker.apply_jump(&mut editor, Entry::Direct);
        assert_eq!(editor.jump_rows, [Some(id("first")), None]);
        assert_eq!(editor.to_input().jump_profile_ids, ["first"]);
        assert!(ConnectionPicker::for_jump(&editor, 2, false, &[]).is_none());
    }
}
