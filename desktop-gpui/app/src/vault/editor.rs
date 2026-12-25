//! Credential Manager state machine.
use crate::{dialogs::Field, ui::ReadOnlyText};
use gpui::ScrollHandle;
use qterm_core::domain::credential::GeneratedPrivateKeyAlgorithm as Algorithm;
use qterm_runtime::account::vault::{Item, Kind};
use std::path::PathBuf;
use zeroize::Zeroizing;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum VaultMode {
    Unlocked,
    Locked,
    Uninitialized,
    Legacy,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CredentialView {
    Empty,
    Detail(usize),
    CreatePassword,
    CreatePrivateKey,
}

#[derive(Clone, Debug)]
pub enum PrivateKeyDraft {
    File {
        path: PathBuf,
        label: String,
    },
    Generated {
        algorithm: Algorithm,
        comment: String,
    },
}

impl PrivateKeyDraft {
    pub fn algorithm_label(algorithm: Algorithm) -> &'static str {
        match algorithm {
            Algorithm::Ed25519 => "Ed25519",
            Algorithm::EcdsaP256 => "ECDSA P-256",
            Algorithm::EcdsaP384 => "ECDSA P-384",
            Algorithm::EcdsaP521 => "ECDSA P-521",
        }
    }
}

pub struct CredentialManager {
    pub mode: VaultMode,
    pub items: Vec<Item>,
    pub view: CredentialView,
    pub name_field: Field,
    pub secret_field: Field,
    pub passphrase_field: Field,
    pub rename_field: Option<Field>,
    pub private_key_draft: Option<PrivateKeyDraft>,
    pub revealed_password: Option<(String, Zeroizing<String>)>,
    pub revealing_id: Option<String>,
    pub(crate) public_key: Option<(String, ReadOnlyText)>,
    pub public_key_loading: Option<String>,
    pub busy: bool,
    pub feedback: Option<(String, bool)>,
    pub pages: crate::ui::transition::Switch<CredentialView>,
    pub stage_dir: f32,
    pub active_field: Option<usize>,
    pub instance: uuid::Uuid,
    pub list_scroll: ScrollHandle,
    pub detail_scroll: ScrollHandle,
}

impl CredentialManager {
    pub fn open(mode: VaultMode, mut items: Vec<Item>, preferred_id: Option<&str>) -> Self {
        items.sort_by_key(|item| matches!(item.kind, Kind::PrivateKey));
        let initial = if mode == VaultMode::Unlocked {
            preferred_id
                .and_then(|id| items.iter().position(|it| it.id == id))
                .or_else(|| {
                    items
                        .iter()
                        .position(|it| matches!(it.kind, Kind::Password))
                })
                .or_else(|| (!items.is_empty()).then_some(0))
        } else {
            None
        };
        Self {
            mode,
            items,
            view: initial.map_or(CredentialView::Empty, CredentialView::Detail),
            name_field: Field::new("凭证名称", String::new(), false).required(),
            secret_field: Field::new("密码", String::new(), true).required(),
            passphrase_field: Field::new("私钥口令（可选）", String::new(), true),
            rename_field: None,
            private_key_draft: None,
            revealed_password: None,
            revealing_id: None,
            public_key: None,
            public_key_loading: None,
            busy: false,
            feedback: None,
            pages: Default::default(),
            stage_dir: 0.0,
            active_field: None,
            instance: uuid::Uuid::new_v4(),
            list_scroll: Default::default(),
            detail_scroll: Default::default(),
        }
    }

    pub fn selected_index(&self) -> Option<usize> {
        match self.view {
            CredentialView::Detail(i) if i < self.items.len() => Some(i),
            _ => None,
        }
    }

    pub fn selected_item(&self) -> Option<&Item> {
        self.selected_index().and_then(|i| self.items.get(i))
    }

    pub(crate) fn current_public_key(&self) -> Option<&ReadOnlyText> {
        let (id, text) = self.public_key.as_ref()?;
        (self.selected_item()?.id == *id).then_some(text)
    }

    pub fn select_item(&mut self, index: usize) {
        if index >= self.items.len() {
            return;
        }
        let prev = self.selected_index();
        self.stage_dir = match prev {
            Some(p) if index < p => -1.0,
            _ => 1.0,
        };
        self.view = CredentialView::Detail(index);
        self.rename_field = None;
        self.active_field = None;
        self.revealed_password = None;
        self.revealing_id = None;
        self.private_key_draft = None;
        self.feedback = None;
        if prev != Some(index) {
            self.public_key = None;
            self.public_key_loading = None;
        }
    }

    pub fn start_create(&mut self, kind: Kind) {
        self.stage_dir = 1.0;
        self.name_field = Field::new("凭证名称", String::new(), false).required();
        self.secret_field = Field::new("密码", String::new(), true).required();
        self.passphrase_field = Field::new("私钥口令（可选）", String::new(), true);
        self.rename_field = None;
        self.private_key_draft = None;
        self.revealed_password = None;
        self.revealing_id = None;
        self.public_key = None;
        self.public_key_loading = None;
        self.feedback = None;
        self.active_field = Some(0);
        self.view = match kind {
            Kind::Password => CredentialView::CreatePassword,
            Kind::PrivateKey => CredentialView::CreatePrivateKey,
        };
    }

    pub fn begin_rename(&mut self) {
        if let Some(key) = self.current_public_key() {
            key.blur();
        }
        if let Some(item) = self.selected_item() {
            let mut field = Field::new("凭证名称", item.name.clone(), false).required();
            field.anchor = 0;
            field.cursor = field.value().len();
            self.rename_field = Some(field);
            self.active_field = Some(0);
            self.feedback = None;
        }
    }

    pub fn cancel_rename(&mut self) {
        self.rename_field = None;
        self.active_field = None;
    }

    pub fn cancel_create(&mut self) {
        self.private_key_draft = None;
        self.active_field = None;
        self.feedback = None;
        self.view = if self.items.is_empty() {
            CredentialView::Empty
        } else {
            CredentialView::Detail(0)
        };
    }

    pub fn can_save_password(&self) -> bool {
        !self.busy
            && !self.name_field.value().trim().is_empty()
            && !self.secret_field.value().is_empty()
    }

    pub fn can_save_private_key(&self) -> bool {
        !self.busy && !self.name_field.value().trim().is_empty() && self.private_key_draft.is_some()
    }

    pub fn private_key_validation_hint(&self) -> &'static str {
        let has_name = !self.name_field.value().trim().is_empty();
        let has_draft = self.private_key_draft.is_some();
        match (has_name, has_draft) {
            (false, false) => "请填写凭证名称并选择或生成私钥",
            (false, true) => "请填写凭证名称",
            (true, false) => "请选择文件或生成私钥",
            (true, true) => "可以保存",
        }
    }

    pub fn current_field_mut(&mut self) -> Option<&mut Field> {
        match self.view {
            CredentialView::Detail(_)
                if self.current_public_key().is_some_and(ReadOnlyText::focused) =>
            {
                None
            }
            CredentialView::Detail(_) => self.rename_field.as_mut(),
            CredentialView::CreatePassword => match self.active_field.unwrap_or(0) {
                0 => Some(&mut self.name_field),
                1 => Some(&mut self.secret_field),
                _ => None,
            },
            CredentialView::CreatePrivateKey => match self.active_field.unwrap_or(0) {
                0 => Some(&mut self.name_field),
                1 if !matches!(
                    self.private_key_draft,
                    Some(PrivateKeyDraft::Generated { .. })
                ) =>
                {
                    Some(&mut self.passphrase_field)
                }
                _ => Some(&mut self.name_field),
            },
            CredentialView::Empty => None,
        }
    }

    pub fn cycle_field(&mut self, reverse: bool) {
        let count = match self.view {
            CredentialView::CreatePassword => 2,
            CredentialView::CreatePrivateKey => {
                if matches!(
                    self.private_key_draft,
                    Some(PrivateKeyDraft::Generated { .. })
                ) {
                    1
                } else {
                    2
                }
            }
            _ => return,
        };
        let cur = self.active_field.unwrap_or(0);
        self.active_field = Some(if reverse {
            (cur + count - 1) % count
        } else {
            (cur + 1) % count
        });
    }
}

#[cfg(test)]
mod tests {
    use super::{CredentialManager, CredentialView, PrivateKeyDraft, VaultMode};
    use qterm_core::domain::credential::GeneratedPrivateKeyAlgorithm as Algorithm;
    use qterm_runtime::account::vault::{Item, Kind};
    use zeroize::Zeroizing;

    fn sample_items() -> Vec<Item> {
        vec![
            Item {
                id: "k1".into(),
                name: "Deploy Key".into(),
                kind: Kind::PrivateKey,
                detail: Some("Ed25519".into()),
            },
            Item {
                id: "p1".into(),
                name: "Prod Root".into(),
                kind: Kind::Password,
                detail: None,
            },
        ]
    }

    #[test]
    fn public_key_selection_is_scoped_to_the_current_credential() {
        let mut items = sample_items();
        items.push(Item {
            id: "k2".into(),
            name: "Second key".into(),
            kind: Kind::PrivateKey,
            detail: None,
        });
        let mut mgr = CredentialManager::open(VaultMode::Unlocked, items, Some("k1"));
        let text = crate::ui::ReadOnlyText::new("first public value");
        mgr.public_key = Some(("k1".into(), text.clone()));
        mgr.public_key_loading = Some("k1".into());
        text.select_all();
        mgr.begin_rename();
        assert!(text.selected_text().is_none());
        assert!(mgr.current_field_mut().is_some());
        text.select_all();
        assert!(mgr.current_field_mut().is_none());
        mgr.select_item(2);
        assert_eq!(mgr.selected_item().unwrap().id, "k2");
        assert!(mgr.current_public_key().is_none());
        assert!(mgr.public_key_loading.is_none());
        mgr.select_item(1);
        assert!(mgr.current_public_key().is_none());
    }

    #[test]
    fn unlocked_manager_sorts_passwords_first_and_clears_reveal_on_switch() {
        let mut mgr = CredentialManager::open(VaultMode::Unlocked, sample_items(), None);
        assert_eq!(mgr.view, CredentialView::Detail(0));
        assert_eq!(mgr.selected_item().unwrap().id, "p1");

        mgr.revealed_password = Some(("p1".into(), Zeroizing::new("secret".into())));
        mgr.select_item(1);
        assert_eq!(mgr.selected_item().unwrap().id, "k1");
        assert!(mgr.revealed_password.is_none());
        assert_eq!(mgr.stage_dir, 1.0);

        mgr.start_create(Kind::PrivateKey);
        assert_eq!(mgr.view, CredentialView::CreatePrivateKey);
        assert!(!mgr.can_save_private_key());
        mgr.name_field.insert("my-key");
        mgr.private_key_draft = Some(PrivateKeyDraft::Generated {
            algorithm: Algorithm::Ed25519,
            comment: String::new(),
        });
        assert!(mgr.can_save_private_key());
        assert_eq!(mgr.private_key_validation_hint(), "可以保存");
    }
}
