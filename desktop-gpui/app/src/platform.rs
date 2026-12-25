//! Native panels are asynchronous. Invalidate their results whenever focus
//! moves to another environment or the current workbench has been locked.
#[cfg(all(qterm_dev, target_os = "macos"))]
pub mod dev_bundle;
pub mod display;
pub mod window;
use crate::workbench::Workbench;
use gpui::{Context, PathPromptOptions};
use std::path::PathBuf;

pub fn suggested(name: &str) -> String {
    if name.trim().is_empty()
        || matches!(name.trim(), "." | "..")
        || name
            .chars()
            .any(|c| c.is_control() || "/\\:<>\"|?*".contains(c))
    {
        "download".to_owned()
    } else {
        name.chars().take(160).collect()
    }
}
impl Workbench {
    pub fn pick_paths(
        &mut self,
        directory: bool,
        multiple: bool,
        cx: &mut Context<Self>,
        done: impl FnOnce(&mut Self, Vec<PathBuf>, &mut Context<Self>) + 'static,
    ) {
        let epoch = self.access_epoch;
        let picker = cx.prompt_for_paths(PathPromptOptions {
            files: !directory,
            directories: directory,
            multiple,
            prompt: None,
        });
        cx.spawn(async move |view, cx| {
            let outcome = picker.await;
            let _ = view.update(cx, |v, cx| {
                if v.access_epoch != epoch || v.env.locked {
                    return;
                }
                match outcome {
                    Ok(Ok(Some(paths))) if !paths.is_empty() => done(v, paths, cx),
                    Ok(Ok(_)) => {}
                    _ => v.message("无法打开系统文件选择器", cx),
                }
            });
        })
        .detach();
    }
    pub fn save_path(
        &mut self,
        name: &str,
        cx: &mut Context<Self>,
        done: impl FnOnce(&mut Self, Option<PathBuf>, &mut Context<Self>) + 'static,
    ) {
        let epoch = self.access_epoch;
        let picker = cx.prompt_for_new_path(
            self.host.root.parent().unwrap_or(&self.host.root),
            Some(&suggested(name)),
        );
        cx.spawn(async move |view, cx| {
            let outcome = picker.await;
            let _ = view.update(cx, |v, cx| {
                if v.access_epoch != epoch || v.env.locked {
                    return;
                }
                match outcome {
                    Ok(Ok(path)) => done(v, path, cx),
                    _ => {
                        // A missing desktop portal must not destroy the parent's
                        // draft. Restore it first so the error stays on the form.
                        done(v, None, cx);
                        v.message("无法打开系统文件选择器", cx);
                    }
                }
            });
        })
        .detach();
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn server_suggested_names_are_never_paths() {
        for s in ["/root", "../secret", "x:y", r"c:\dir", "..", "a\nb"] {
            assert_eq!(suggested(s), "download")
        }
        assert_eq!(suggested("中文 file.txt"), "中文 file.txt");
    }
}

#[cfg(all(windows, not(debug_assertions)))]
pub fn startup_error(message: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};
    let title: Vec<_> = "Qterm GPUI\0".encode_utf16().collect();
    let body: Vec<_> = message
        .chars()
        .filter(|c| *c != '\0')
        .take(1024)
        .chain(std::iter::once('\0'))
        .collect::<String>()
        .encode_utf16()
        .collect();
    // SAFETY: both buffers live through this synchronous call and are NUL-terminated.
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            body.as_ptr(),
            title.as_ptr(),
            MB_OK | MB_ICONERROR,
        );
    }
}
