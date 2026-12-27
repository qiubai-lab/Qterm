mod field;
pub(crate) mod field_line;
mod guide;
mod navigation;
mod server_color;
mod submission;
mod terminal_link;
mod unsaved;
mod view;
use crate::{ui::ButtonTone, workbench::Workbench};
pub use field::Field;
use gpui::{Context, KeyDownEvent, Window};
use std::time::Instant;
use submission::ChoiceAction;
pub(crate) use submission::Submission;

pub(super) type Callback =
    Box<dyn FnOnce(&mut Workbench, &mut [Field], &mut Window, &mut Context<Workbench>)>;

pub struct Choice {
    pub(super) label: String,
    pub(super) icon: &'static str,
    pub(super) tone: ButtonTone,
    run: Option<ChoiceAction>,
}

pub struct Dialog {
    pub(crate) layer_id: u64,
    transition: crate::ui::transition::Transition,
    scroll: gpui::ScrollHandle,
    pub(crate) button_bounds: Option<gpui::ScrollHandle>,
    pub title: String,
    pub(super) subtitle: Option<String>,
    pub(super) status_pill: Option<(String, bool)>,
    description: String,
    pub(super) detail_card: Option<String>,
    pub(crate) link_target: Option<crate::ui::ReadOnlyText>,
    save_failure: Option<unsaved::SaveFailure>,
    width: f32,
    pub(super) footer_mode: bool,
    pub fields: Vec<Field>,
    choices: Vec<Choice>,
    pending: Option<(usize, &'static str)>,
    pub selected: usize,
    cancel: Option<Callback>,
    pub error: Option<String>,
    pub persistent: bool,
    pub closing: bool,
    pub close_after_save: bool,
    pub connection_editor: Option<crate::profiles::manager::ConnectionEditor>,
    pub credential_manager: Option<crate::vault::editor::CredentialManager>,
    pub(crate) key_algorithm: Option<crate::vault::KeyAlgorithmPicker>,
    pub network_dialog: Option<crate::panels::network::dialogs::NetworkDialog>,
    pub server_manager: Option<crate::servers::manager::ServerManager>,
    server_color: Option<server_color::ServerColor>,
    pub env_menu: Option<crate::servers::env_menu::EnvMenu>,
    pub server_login_dialog: Option<crate::servers::admission::ServerLoginDialog>,
    pub settings_editor: Option<crate::settings::editor::SettingsEditor>,
    pub sync_wizard: Option<Box<crate::settings::sync::Wizard>>,
    pub merge_wizard: Option<crate::settings::merge::MergeWizard>,
    pub git_repo_dialog: Option<crate::panels::git::menus::GitRepoDialog>,
    pub git_preview_dialog: Option<crate::panels::git::preview::GitPreviewDialog>,
    pub workspace_origin_dialog: Option<crate::workspace::tabs::OriginPicker>,
    pub access_log_dialog: Option<crate::servers::log::AccessLogDialog>,
    pub host_info_dialog: Option<crate::picker::HostInfoDialog>,
    pub upload_confirm_dialog: Option<crate::panels::files::transfers::UploadConfirmDialog>,
    pub about_dialog: bool,
    guide: Option<guide::Guide>,
}

impl Dialog {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            layer_id: 0,
            transition: Default::default(),
            title: title.into(),
            subtitle: None,
            status_pill: None,
            description: String::new(),
            detail_card: None,
            link_target: None,
            save_failure: None,
            width: 440.,
            footer_mode: false,
            fields: Vec::new(),
            choices: Vec::new(),
            pending: None,
            selected: 0,
            cancel: None,
            error: None,
            persistent: false,
            closing: false,
            close_after_save: false,
            connection_editor: None,
            credential_manager: None,
            key_algorithm: None,
            network_dialog: None,
            server_manager: None,
            server_color: None,
            env_menu: None,
            server_login_dialog: None,
            settings_editor: None,
            merge_wizard: None,
            sync_wizard: None,
            git_repo_dialog: None,
            git_preview_dialog: None,
            workspace_origin_dialog: None,
            access_log_dialog: None,
            host_info_dialog: None,
            upload_confirm_dialog: None,
            about_dialog: false,
            guide: None,
            scroll: Default::default(),
            button_bounds: None,
        }
    }
    pub fn wide(mut self) -> Self {
        self.width = 540.;
        self
    }
    pub fn subtitle(mut self, text: impl Into<String>) -> Self {
        self.subtitle = Some(text.into());
        self
    }
    pub fn status_pill(mut self, text: impl Into<String>, positive: bool) -> Self {
        self.status_pill = Some((text.into(), positive));
        self
    }
    pub fn description(mut self, text: impl Into<String>) -> Self {
        self.description = text.into();
        self
    }
    pub fn detail_card(mut self, text: impl Into<String>) -> Self {
        self.detail_card = Some(text.into());
        self
    }
    pub fn footer(mut self) -> Self {
        self.footer_mode = true;
        self
    }
    pub fn about_mode(mut self) -> Self {
        self.about_dialog = true;
        self
    }
    pub fn git_repo_dialog(mut self, dialog: crate::panels::git::menus::GitRepoDialog) -> Self {
        self.git_repo_dialog = Some(dialog);
        self
    }
    pub fn git_preview_dialog(
        mut self,
        dialog: crate::panels::git::preview::GitPreviewDialog,
    ) -> Self {
        self.git_preview_dialog = Some(dialog);
        self
    }
    pub fn workspace_origin_dialog(mut self, picker: crate::workspace::tabs::OriginPicker) -> Self {
        self.workspace_origin_dialog = Some(picker);
        self
    }
    pub fn access_log_dialog(mut self, log: crate::servers::log::AccessLogDialog) -> Self {
        self.access_log_dialog = Some(log);
        self
    }
    pub fn host_info_dialog(mut self, info: crate::picker::HostInfoDialog) -> Self {
        self.host_info_dialog = Some(info);
        self
    }
    pub fn upload_confirm_dialog(
        mut self,
        upload: crate::panels::files::transfers::UploadConfirmDialog,
    ) -> Self {
        self.upload_confirm_dialog = Some(upload);
        self
    }
    pub fn connection_editor(mut self, editor: crate::profiles::manager::ConnectionEditor) -> Self {
        self.connection_editor = Some(editor);
        self
    }
    pub fn credential_manager(mut self, manager: crate::vault::editor::CredentialManager) -> Self {
        self.credential_manager = Some(manager);
        self
    }
    pub fn network_dialog(
        mut self,
        dialog: crate::panels::network::dialogs::NetworkDialog,
    ) -> Self {
        self.network_dialog = Some(dialog);
        self
    }
    pub fn server_manager(mut self, manager: crate::servers::manager::ServerManager) -> Self {
        self.server_manager = Some(manager);
        self
    }
    pub fn env_menu(mut self, menu: crate::servers::env_menu::EnvMenu) -> Self {
        self.env_menu = Some(menu);
        self
    }
    pub fn server_login_dialog(
        mut self,
        dialog: crate::servers::admission::ServerLoginDialog,
    ) -> Self {
        self.server_login_dialog = Some(dialog);
        self
    }
    pub fn settings_editor(mut self, editor: crate::settings::editor::SettingsEditor) -> Self {
        self.settings_editor = Some(editor);
        self
    }
    pub fn merge_wizard(mut self, wizard: crate::settings::merge::MergeWizard) -> Self {
        self.merge_wizard = Some(wizard);
        self
    }
    pub fn field(mut self, label: &str, value: impl Into<String>) -> Self {
        self.fields.push(Field::new(label, value.into(), false));
        self
    }
    pub fn secret(mut self, label: &str) -> Self {
        self.fields.push(Field::new(label, String::new(), true));
        self
    }
    pub fn action(
        self,
        icon: &'static str,
        label: impl Into<String>,
        run: impl FnOnce(&mut Workbench, &mut [Field], &mut Window, &mut Context<Workbench>) + 'static,
    ) -> Self {
        self.choice(icon, label, ButtonTone::Default, run)
    }
    pub fn primary_action(
        self,
        icon: &'static str,
        label: impl Into<String>,
        run: impl FnOnce(&mut Workbench, &mut [Field], &mut Window, &mut Context<Workbench>) + 'static,
    ) -> Self {
        self.choice(icon, label, ButtonTone::Primary, run)
    }
    pub fn danger_action(
        self,
        icon: &'static str,
        label: impl Into<String>,
        run: impl FnOnce(&mut Workbench, &mut [Field], &mut Window, &mut Context<Workbench>) + 'static,
    ) -> Self {
        self.choice(icon, label, ButtonTone::Danger, run)
    }
    pub fn danger_filled_action(
        self,
        icon: &'static str,
        label: impl Into<String>,
        run: impl FnOnce(&mut Workbench, &mut [Field], &mut Window, &mut Context<Workbench>) + 'static,
    ) -> Self {
        self.choice(icon, label, ButtonTone::DangerFilled, run)
    }
    fn choice(
        mut self,
        icon: &'static str,
        label: impl Into<String>,
        tone: ButtonTone,
        run: impl FnOnce(&mut Workbench, &mut [Field], &mut Window, &mut Context<Workbench>) + 'static,
    ) -> Self {
        self.choices.push(Choice {
            label: label.into(),
            icon,
            tone,
            run: Some(ChoiceAction::Close(Box::new(run))),
        });
        self
    }
    pub fn cancel(
        mut self,
        run: impl FnOnce(&mut Workbench, &mut [Field], &mut Window, &mut Context<Workbench>) + 'static,
    ) -> Self {
        self.cancel = Some(Box::new(run));
        self
    }
    pub fn current_field(&mut self) -> Option<&mut Field> {
        if self.is_submitting() {
            return None;
        }
        if let Some(ed) = self.connection_editor.as_mut() {
            return ed.current_field_mut();
        }
        if let Some(cm) = self.credential_manager.as_mut() {
            return cm.current_field_mut();
        }
        if let Some(nd) = self.network_dialog.as_mut() {
            return nd.current_field_mut();
        }
        if let Some(repo) = self.git_repo_dialog.as_mut() {
            repo.selected = None;
            return self.fields.first_mut();
        }
        if let Some(sm) = self.server_manager.as_mut() {
            return sm.current_field_mut(false);
        }
        if let Some(ed) = self.settings_editor.as_mut() {
            return ed.current_field_mut();
        }
        if let Some(w) = self.merge_wizard.as_mut() {
            return w.current_field_mut();
        }
        self.fields.get_mut(self.selected)
    }
    pub fn initial(mut self, pos: usize) -> Self {
        self.selected = pos;
        self
    }
}

impl Workbench {
    pub fn show(&mut self, mut dialog: Dialog, cx: &mut Context<Self>) {
        self.retire_popover(cx);
        crate::ui::clear_hover_tip(cx);
        if self.dialogs.is_empty() {
            self.report_focus(false)
        }
        self.marked.abandon();
        self.caret = None;
        self.tab_ui.cancel_edit();
        self.cancel_pointer();
        self.notice = None;
        self.overlay_seq = self.overlay_seq.wrapping_add(1);
        dialog.layer_id = self.overlay_seq;
        if let Some(parent) = self.dialogs.last_mut() {
            parent.closing = true;
        }
        self.dialogs.push(dialog);
        cx.notify();
    }
    fn retire_dialog(&mut self, cx: &mut Context<Self>) -> Option<Dialog> {
        let mut dialog = self.dialogs.pop()?;
        self.password_reveal = None;
        self.marked.abandon();
        crate::ui::clear_hover_tip(cx);
        dialog.closing = true;
        if let Some(parent) = self.dialogs.last_mut() {
            parent.closing = false;
        }
        cx.notify();
        Some(dialog)
    }

    pub fn close_top_dialog(&mut self, cx: &mut Context<Self>) {
        let Some(dialog) = self.retire_dialog(cx) else {
            return;
        };
        self.keep_exit_layer(dialog, cx);
        if self.dialogs.is_empty() {
            self.report_focus(self.active);
        }
    }

    fn keep_exit_layer(&mut self, mut dialog: Dialog, cx: &Context<Self>) -> Vec<Field> {
        let fields = std::mem::take(&mut dialog.fields);
        if cx.reduce_motion() || dialog.transition.hidden() {
            return fields;
        }
        // Only the active command receives the originals. A fading form
        // retains the labels and masked values, without executable actions.
        dialog.fields = fields.iter().map(Field::presentation).collect();
        dialog.cancel = None;
        for choice in &mut dialog.choices {
            choice.run = None;
        }
        if let Some(mgr) = &mut dialog.credential_manager {
            mgr.revealed_password = None;
            mgr.secret_field = mgr.secret_field.presentation();
            mgr.passphrase_field = mgr.passphrase_field.presentation();
        }
        if let Some(w) = &mut dialog.sync_wizard {
            w.cancel();
        }
        if let Some(wizard) = &mut dialog.merge_wizard {
            wizard.password_field = wizard.password_field.presentation();
            wizard.verified_password = None;
        }
        self.closing_dialogs.push(dialog);
        fields
    }

    pub fn dismiss(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.dialogs.last().is_some_and(|d| d.persistent) {
            return;
        }
        self.finish(None, window, cx);
    }
    pub(crate) fn submit_top_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(index) = self
            .dialogs
            .last()
            .and_then(|d| d.choices.len().checked_sub(1))
        else {
            return;
        };
        self.finish(Some(index), window, cx);
    }
    pub(crate) fn finish(
        &mut self,
        selected: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(d) = self.dialogs.last_mut() else {
            return;
        };
        if d.is_submitting() {
            return;
        }
        if d.invalid_server_color()
            && selected
                .and_then(|i| d.choices.get(i))
                .is_some_and(|c| c.tone == ButtonTone::Primary)
        {
            return;
        }
        if let Some((submission, run, mut fields)) = selected.and_then(|i| d.start_submission(i)) {
            self.marked.abandon();
            self.cancel_pointer();
            self.last_input = Instant::now();
            window.focus(&self.focus, cx);
            cx.notify();
            run(self, &mut fields, submission, cx);
            return;
        }
        let Some(mut d) = self.retire_dialog(cx) else {
            return;
        };
        let run = match selected {
            Some(index) => d
                .choices
                .get_mut(index)
                .and_then(|choice| match choice.run.take()? {
                    ChoiceAction::Close(run) => Some(run),
                    ChoiceAction::Submit(..) => unreachable!(),
                }),
            None => d.cancel.take(),
        };
        // Register the exit before the callback, which may lock or switch environments.
        let id = d.layer_id;
        let guide = d.guide.is_some();
        let mut fields = self.keep_exit_layer(d, cx);
        if let Some(run) = run {
            run(self, &mut fields, window, cx)
        }
        if guide && let Some(next) = self.dialogs.last_mut().filter(|d| d.guide.is_some()) {
            // All steps inhabit one surface. Keep the keyed card and highlight alive.
            next.layer_id = id;
            if let Some(i) = self
                .closing_dialogs
                .iter()
                .position(|old| old.layer_id == id)
            {
                next.transition = self.closing_dialogs.remove(i).transition;
            }
        }
        self.last_input = Instant::now();
        window.focus(&self.focus, cx);
        if self.dialogs.is_empty() {
            self.clear_unread();
            self.report_focus(true);
        }
        cx.notify();
    }
    pub fn dialog_key(
        &mut self,
        e: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(dialog) = self.dialogs.last_mut() else {
            return false;
        };
        if dialog.is_submitting() {
            return true;
        }
        let key = e.keystroke.key.as_str();
        let m = e.keystroke.modifiers;
        if (m.platform || m.control)
            && let Some(target) = dialog.copy_target()
        {
            match key {
                "a" => {
                    target.select_all();
                    cx.notify();
                    return true;
                }
                "c" => {
                    if !self.smoke
                        && let Some(text) = target.selected_text()
                    {
                        cx.write_to_clipboard(gpui::ClipboardItem::new_string(text.to_owned()));
                    }
                    return true;
                }
                _ => {}
            }
        }
        if dialog.host_info_dialog.is_some() {
            if key == "escape" {
                self.dismiss(window, cx);
                return true;
            }
            return false;
        }
        if dialog.upload_confirm_dialog.is_some() {
            match key {
                "escape" => {
                    self.dismiss(window, cx);
                    return true;
                }
                "enter" | "return" => {
                    self.submit_upload_confirm(cx);
                    return true;
                }
                _ => return false,
            }
        }
        if let Some(login) = dialog.server_login_dialog.as_ref() {
            match key {
                "escape" => self.dismiss(window, cx),
                "tab" => {
                    dialog.selected = login.next_focus(dialog.selected, m.shift);
                    self.marked.abandon();
                    cx.notify();
                }
                "space" if dialog.selected == dialog.fields.len() => {
                    login.remember.set(!login.remember.get());
                    cx.notify();
                }
                "enter" | "return" => {
                    let submit_idx = dialog.choices.len().saturating_sub(1);
                    self.finish(Some(submit_idx), window, cx);
                }
                _ if dialog
                    .fields
                    .get_mut(dialog.selected)
                    .is_some_and(|f| f.key(key, m, cx)) =>
                {
                    cx.notify();
                }
                _ => return false,
            }
            return true;
        }
        if let Some(preview) = dialog.git_preview_dialog.as_mut() {
            match key {
                "escape" => {
                    if preview.files_expanded {
                        preview.files_expanded = false;
                        cx.notify();
                    } else {
                        self.dismiss(window, cx);
                    }
                }
                "left" => self.step_git_preview(-1, cx),
                "right" => self.step_git_preview(1, cx),
                _ => return false,
            }
            return true;
        }
        if let Some(log) = dialog.access_log_dialog.as_mut() {
            let count = log.entries.len();
            match key {
                "escape" => self.dismiss(window, cx),
                "up" | "down" if count > 0 => {
                    if key == "up" {
                        log.selected = log.selected.saturating_sub(1);
                    } else {
                        log.selected = (log.selected + 1).min(count - 1);
                    }
                    log.scroll.scroll_to_item(log.selected);
                }
                _ => return false,
            }
            cx.notify();
            return true;
        }
        if let Some(picker) = dialog.workspace_origin_dialog.as_mut() {
            let count = picker.options.len();
            match key {
                "escape" => self.dismiss(window, cx),
                "enter" | "return" => self.confirm_workspace_origin(None, window, cx),
                "up" | "down" | "tab" if count > 0 => {
                    let prev = key == "up" || (key == "tab" && m.shift);
                    for _ in 0..count {
                        picker.selected =
                            (picker.selected + if prev { count - 1 } else { 1 }) % count;
                        if picker.options[picker.selected].available {
                            break;
                        }
                    }
                }
                _ => return false,
            }
            cx.notify();
            return true;
        }
        if dialog.git_repo_dialog.is_some() {
            match key {
                "escape" => self.dismiss(window, cx),
                "enter" | "return" => self.submit_git_repo_dialog(window, cx),
                _ if !e.prefer_character_input => {
                    if !dialog.fields.first_mut().is_some_and(|f| f.key(key, m, cx)) {
                        return false;
                    }
                    if let Some(repo) = dialog.git_repo_dialog.as_mut() {
                        repo.selected = None;
                    }
                    dialog.error = None;
                    window.notify_text_input_changed(&self.focus);
                }
                _ => return false,
            }
            cx.notify();
            return true;
        }
        if let Some(ed) = dialog.connection_editor.as_mut() {
            if ed.saving {
                return true;
            }
            match key {
                "f" if m.control || m.platform => {
                    ed.active_field = Some(4);
                    ed.filter.anchor = 0;
                    ed.filter.cursor = ed.filter.value().len();
                    self.marked.abandon();
                }
                "escape" if ed.active_field == Some(4) => {
                    ed.filter.take();
                    ed.active_field =
                        (ed.tab == crate::profiles::manager::EditorTab::Basic).then_some(0);
                }
                "enter" | "return" if ed.active_field == Some(4) => {
                    let query = ed.filter.value().trim().to_lowercase();
                    if let Some(profile) = ed
                        .directory
                        .profiles
                        .iter()
                        .find(|p| crate::picker::index_key(p).contains(&query))
                        .cloned()
                    {
                        ed.tab = crate::profiles::manager::EditorTab::Basic;
                        ed.load_profile(&profile);
                    }
                }
                "escape" => self.dismiss(window, cx),
                "enter" | "return" => {
                    self.save_inline_profile(cx);
                }
                "tab" => {
                    if ed.tab == crate::profiles::manager::EditorTab::Basic {
                        let cur = ed.active_field.unwrap_or(0);
                        ed.active_field = Some(if m.shift {
                            (cur + 4) % 5
                        } else {
                            (cur + 1) % 5
                        });
                        self.marked.abandon();
                    }
                }
                _ if !e.prefer_character_input => {
                    if !ed.current_field_mut().is_some_and(|f| f.key(key, m, cx)) {
                        return false;
                    }
                    window.notify_text_input_changed(&self.focus);
                }
                _ => return false,
            }
            cx.notify();
            return true;
        }
        if let Some(cm) = dialog.credential_manager.as_mut() {
            use crate::vault::editor::CredentialView;
            if cm.busy {
                return true;
            }
            let renaming = cm.rename_field.is_some();
            if let Some(text) = cm.current_public_key()
                && (!renaming || text.focused())
            {
                let handled = match key {
                    "a" if m.platform || m.control => {
                        text.select_all();
                        true
                    }
                    "c" if m.platform || m.control => {
                        self.copy_public_key(true, cx);
                        return true;
                    }
                    "escape" if text.focused() => {
                        text.blur();
                        true
                    }
                    _ => false,
                };
                if handled {
                    cx.notify();
                    return true;
                }
            }
            let view = cm.view;
            match key {
                "escape" if renaming => {
                    cm.cancel_rename();
                }
                "escape"
                    if matches!(
                        view,
                        CredentialView::CreatePassword | CredentialView::CreatePrivateKey
                    ) =>
                {
                    cm.cancel_create();
                }
                "escape" => self.dismiss(window, cx),
                "enter" | "return" if renaming => {
                    self.commit_credential_rename(cx);
                    return true;
                }
                "enter" | "return" if view == CredentialView::CreatePassword => {
                    self.save_new_password_credential(cx);
                    return true;
                }
                "enter" | "return" if view == CredentialView::CreatePrivateKey => {
                    self.save_new_private_key_credential(cx);
                    return true;
                }
                "tab"
                    if matches!(
                        view,
                        CredentialView::CreatePassword | CredentialView::CreatePrivateKey
                    ) =>
                {
                    cm.cycle_field(m.shift);
                    self.marked.abandon();
                }
                "up" | "down"
                    if !renaming
                        && !cm.items.is_empty()
                        && matches!(view, CredentialView::Detail(_)) =>
                {
                    let len = cm.items.len();
                    let cur = cm.selected_index().unwrap_or(0);
                    let next = if key == "up" {
                        (cur + len - 1) % len
                    } else {
                        (cur + 1) % len
                    };
                    cm.list_scroll.scroll_to_item(next);
                    self.select_credential_item(next, cx);
                    return true;
                }
                _ if !e.prefer_character_input => {
                    if !cm.current_field_mut().is_some_and(|f| f.key(key, m, cx)) {
                        return false;
                    }
                    window.notify_text_input_changed(&self.focus);
                }
                _ => return false,
            }
            cx.notify();
            return true;
        }
        if dialog.env_menu.is_some() {
            if matches!(key, "escape" | "tab") {
                self.dismiss(window, cx);
                return true;
            }
            return false;
        }
        if let Some(selected_origin) = dialog
            .server_manager
            .as_ref()
            .map(|m| m.selected_entry().map(|e| e.origin.clone()))
        {
            let locked_endpoint = selected_origin
                .as_deref()
                .is_some_and(|o| self.server_origin_connected(o));
            let Some(sm) = self
                .dialogs
                .last_mut()
                .and_then(|d| d.server_manager.as_mut())
            else {
                return false;
            };
            if sm.busy {
                return true;
            }
            match key {
                "escape" => self.dismiss(window, cx),
                "enter" | "return" | "space"
                    if sm.active_field == crate::servers::manager::ServerManager::COLOR_FIELD =>
                {
                    self.open_server_color_picker(cx);
                    return true;
                }
                "enter" | "return" => {
                    self.submit_server_manager(true, cx);
                    return true;
                }
                "tab" => {
                    sm.cycle_field(locked_endpoint, m.shift);
                    self.marked.abandon();
                }
                "up" | "down" if !sm.entries.is_empty() => {
                    let len = sm.entries.len();
                    let next = match sm.selected {
                        None => 0,
                        Some(cur) if key == "up" => (cur + len - 1) % len,
                        Some(cur) => (cur + 1) % len,
                    };
                    sm.select(Some(next));
                    sm.list_scroll.scroll_to_item(next);
                    self.marked.abandon();
                }
                _ if !e.prefer_character_input => {
                    if !sm
                        .current_field_mut(locked_endpoint)
                        .is_some_and(|f| f.key(key, m, cx))
                    {
                        return false;
                    }
                    sm.status = None;
                    window.notify_text_input_changed(&self.focus);
                }
                _ => return false,
            }
            cx.notify();
            return true;
        }
        if let Some(nd) = dialog.network_dialog.as_mut() {
            use crate::panels::network::dialogs::NetworkDialog;
            match (nd, key) {
                (_, "escape") => self.dismiss(window, cx),
                (NetworkDialog::EditRule(_), "enter" | "return") => {
                    self.submit_network_rule_dialog(cx);
                    return true;
                }
                (NetworkDialog::EditRule(ed), "tab") => {
                    ed.cycle_field(m.shift);
                    self.marked.abandon();
                }
                (NetworkDialog::EditRule(ed), _) if !e.prefer_character_input => {
                    if !ed.current_field_mut().is_some_and(|f| f.key(key, m, cx)) {
                        return false;
                    }
                    ed.validation = None;
                    window.notify_text_input_changed(&self.focus);
                }
                _ => return false,
            }
            cx.notify();
            return true;
        }
        if let Some(w) = dialog.sync_wizard.as_mut() {
            if dialog.persistent {
                return true;
            }
            match key {
                "escape" => self.dismiss(window, cx),
                "enter" | "return" => self.sync_next(cx),
                "tab" if !dialog.fields.is_empty() => {
                    dialog.selected = (dialog.selected + if m.shift { 2 } else { 1 }) % 3;
                    self.marked.abandon();
                }
                _ if !e.prefer_character_input => {
                    if !dialog
                        .fields
                        .get_mut(dialog.selected)
                        .is_some_and(|f| f.key(key, m, cx))
                    {
                        return false;
                    }
                    w.error = None;
                    window.notify_text_input_changed(&self.focus);
                }
                _ => return false,
            }
            cx.notify();
            return true;
        }
        if let Some(w) = dialog.merge_wizard.as_mut() {
            use crate::settings::merge::MergeStep;
            if w.busy {
                return true;
            }
            match key {
                "escape" if w.show_details => {
                    w.show_details = false;
                }
                "escape" => self.dismiss(window, cx),
                "enter" | "return" => match w.step {
                    MergeStep::Source if w.scan.is_some() => self.merge_enter_confirm(cx),
                    MergeStep::Confirm if w.needs_password() => self.merge_verify_password(cx),
                    MergeStep::Confirm if w.preview.as_ref().is_some_and(|p| p.changed) => {
                        self.merge_commit(cx)
                    }
                    MergeStep::Done => self.dismiss(window, cx),
                    _ => {}
                },
                _ if !e.prefer_character_input => {
                    if !w.current_field_mut().is_some_and(|f| f.key(key, m, cx)) {
                        return false;
                    }
                    window.notify_text_input_changed(&self.focus);
                }
                _ => return false,
            }
            cx.notify();
            return true;
        }
        if let Some(ed) = dialog.settings_editor.as_mut() {
            use crate::settings::editor::SettingsTab;
            match key {
                "escape" => self.dismiss(window, cx),
                "enter" | "return" => match ed.tab {
                    SettingsTab::Appearance => self.apply_settings_appearance(cx),
                    SettingsTab::Typography => self.apply_settings_typography(cx),
                    SettingsTab::Security => self.apply_settings_security(cx),
                    SettingsTab::General => self.apply_settings_general(cx),
                    SettingsTab::About => self.about(cx),
                    _ => {}
                },
                "tab" => {
                    ed.cycle_field(m.shift);
                    self.marked.abandon();
                }
                "up" | "down" => {
                    ed.step_tab(if key == "up" { -1 } else { 1 });
                    self.marked.abandon();
                }
                _ if !e.prefer_character_input => {
                    if !ed.current_field_mut().is_some_and(|f| f.key(key, m, cx)) {
                        return false;
                    }
                    ed.clear_feedback();
                    window.notify_text_input_changed(&self.focus);
                }
                _ => return false,
            }
            cx.notify();
            return true;
        }
        match key {
            "escape" => self.dismiss(window, cx),
            "enter" | "return" if dialog.picker_selected() => self.submit_top_dialog(window, cx),
            "enter" | "return" => {
                let index = dialog.enter_choice();
                self.finish(Some(index), window, cx);
            }
            _ if dialog.navigate_picker(key) => {}
            _ if dialog.navigate(key, m.shift, self.notice.is_some()) => self.marked.abandon(),
            _ if !e.prefer_character_input => {
                if !dialog.current_field().is_some_and(|f| f.key(key, m, cx)) {
                    return false;
                }
                window.notify_text_input_changed(&self.focus);
            }
            _ => return false,
        }
        cx.notify();
        true
    }
}
