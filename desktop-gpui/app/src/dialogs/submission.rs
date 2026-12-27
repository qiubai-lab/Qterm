//! Asynchronous primary actions keep their form mounted until the result arrives.
use super::{Callback, Choice, Dialog, Field};
use crate::{ui::ButtonTone, workbench::Workbench};
use gpui::Context;
use std::rc::Rc;

type Submit = dyn Fn(&mut Workbench, &mut [Field], Submission, &mut Context<Workbench>);

pub(super) enum ChoiceAction {
    Close(Callback),
    Submit(&'static str, Rc<Submit>),
}

/// Only the dialog that started a request may receive its completion.
#[derive(Clone, Copy)]
pub(crate) struct Submission(u64);

impl Dialog {
    pub(crate) fn submit_action(
        mut self,
        icon: &'static str,
        label: &str,
        status: &'static str,
        run: impl Fn(&mut Workbench, &mut [Field], Submission, &mut Context<Workbench>) + 'static,
    ) -> Self {
        self.choices.push(Choice {
            label: label.to_owned(),
            icon,
            tone: ButtonTone::Primary,
            run: Some(ChoiceAction::Submit(status, Rc::new(run))),
        });
        self
    }

    pub(crate) fn is_submitting(&self) -> bool {
        self.pending.is_some()
    }

    pub(crate) fn pending_status(&self, index: usize) -> Option<&'static str> {
        self.pending.filter(|(i, _)| *i == index).map(|(_, s)| s)
    }

    pub(crate) fn start_submission(
        &mut self,
        index: usize,
    ) -> Option<(Submission, Rc<Submit>, Vec<Field>)> {
        if self.is_submitting() {
            return None;
        }
        let ChoiceAction::Submit(status, run) = self.choices.get(index)?.run.as_ref()? else {
            return None;
        };
        self.pending = Some((index, status));
        self.error = None;
        // Only the operation receives the original secrets. The disabled form
        // keeps the same masked text, just like a dialog during its exit.
        let masked = self.fields.iter().map(Field::presentation).collect();
        Some((
            Submission(self.layer_id),
            run.clone(),
            std::mem::replace(&mut self.fields, masked),
        ))
    }
}

impl Submission {
    pub(crate) fn is_current(self, v: &Workbench) -> bool {
        v.dialogs
            .last()
            .is_some_and(|d| d.layer_id == self.0 && d.is_submitting())
    }

    pub(crate) fn close(self, v: &mut Workbench, cx: &mut Context<Workbench>) {
        if self.is_current(v) {
            v.close_top_dialog(cx);
        } else {
            // A separate modal (e.g. an unsaved-workspace prompt) may now be
            // on top. Don't leave a finished form disabled underneath it.
            v.dialogs
                .retain(|d| d.layer_id != self.0 || !d.is_submitting());
        }
    }

    pub(crate) fn resume<'a>(
        self,
        v: &'a mut Workbench,
        cx: &mut Context<Workbench>,
    ) -> Option<&'a mut Dialog> {
        let d = v
            .dialogs
            .iter_mut()
            .find(|d| d.layer_id == self.0 && d.is_submitting())?;
        d.pending = None;
        if let Some(i) = d.fields.iter().position(|f| f.secret) {
            d.selected = i;
        }
        for field in d.fields.iter_mut().filter(|f| f.secret) {
            field.take();
        }
        cx.notify();
        Some(d)
    }

    pub(crate) fn fail(
        self,
        v: &mut Workbench,
        error: impl Into<String>,
        cx: &mut Context<Workbench>,
    ) {
        if let Some(d) = self.resume(v, cx) {
            d.error = Some(error.into());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn submission_retains_only_masked_secrets_and_runs_once() {
        let mut dialog = Dialog::new("连接")
            .field("服务器地址", "https://example.invalid")
            .secret("密码")
            .footer()
            .action("close", "取消", |_, _, _, _| {})
            .submit_action("connect", "登录", "登录中", |_, _, _, _| {});
        dialog.error = Some("上次失败".into());
        dialog.fields[1].insert("abc中文");
        assert!(dialog.start_submission(0).is_none());
        let (_, _, fields) = dialog.start_submission(1).unwrap();
        assert_eq!(fields[1].value(), "abc中文");
        assert_eq!(dialog.fields[0].value(), fields[0].value());
        assert_eq!(dialog.fields[1].value(), "•••••");
        assert!(dialog.fields[1].secret);
        assert!(dialog.error.is_none());
        assert_eq!(dialog.pending_status(0), None);
        assert_eq!(dialog.pending_status(1), Some("登录中"));
        assert!(dialog.current_field().is_none());
        assert!(dialog.start_submission(1).is_none());
    }
}
