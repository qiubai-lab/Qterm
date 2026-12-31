//! Qterm outline icon paths, shared visual vocabulary with Icon.tsx.
use gpui::{AssetSource, SharedString};
use std::borrow::Cow;
pub struct Icons;
impl AssetSource for Icons {
    fn load(&self, path: &str) -> anyhow::Result<Option<Cow<'static, [u8]>>> {
        let path = path.strip_suffix(".svg").unwrap_or(path);
        let body = match path {
            "bell" => {
                r#"<path d="M6 10a6 6 0 0 1 12 0v3l2 4H4l2-4v-3ZM10 20a2.5 2.5 0 0 0 4 0M12 2v2"/>"#
            }
            "unlock" => {
                r#"<rect x="4" y="10" width="16" height="11" rx="2"/><path d="M8 10V7a4 4 0 0 1 8 0M12 14v3"/>"#
            }
            "workspace" => {
                r#"<rect x="3" y="4" width="18" height="16" rx="3"/><path d="M8 4v16"/>"#
            }
            "plus" => r#"<path d="M12 5v14M5 12h14"/>"#,
            "terminalPrompt" => r#"<path stroke-width="2.2" d="m4 6 6 6-6 6m9 0h7"/>"#,
            "terminal" => {
                r#"<rect x="3" y="4" width="18" height="16" rx="3"/><path d="m7 9 3 3-3 3M13 15h4"/>"#
            }
            "git" => {
                r#"<circle cx="6" cy="5" r="2"/><circle cx="6" cy="19" r="2"/><circle cx="18" cy="12" r="2"/><path d="M6 7v10M8 7c0 3 2 5 8 5"/>"#
            }
            "submodule" => {
                r#"<circle cx="7" cy="7" r="2"/><circle cx="17" cy="17" r="2"/><path d="M7 9v2.5a5.5 5.5 0 0 0 5.5 5.5H15"/>"#
            }
            "mergeConflict" => {
                r#"<circle cx="6" cy="5" r="1.8"/><circle cx="6" cy="19" r="1.8"/><circle cx="18" cy="12" r="1.8"/><path d="M6 7v10M8 7c0 2.8 1.8 5 8 5M12 8.5v3M12 14.8h.01"/>"#
            }
            "browser" => {
                r#"<rect x="3" y="4" width="18" height="16" rx="3"/><path d="M3 9h18M7 6.5h.01M10 6.5h.01"/>"#
            }
            "externalLink" => {
                r#"<path d="M14 3h7v7M21 3 10 14M10 5H5a2 2 0 0 0-2 2v12a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-5"/>"#
            }
            "upgradeCircle" => {
                r#"<circle cx="12" cy="12" r="9"/><path d="m16 12-4-4-4 4"/><path d="M12 16V8"/>"#
            }
            "circleArrow" => {
                r#"<circle cx="12" cy="12" r="9"/><path d="M9 15 15 9"/><path d="M10 9h5v5"/>"#
            }
            "bookmark" => {
                r#"<path d="m12 3 2.8 5.7 6.2.9-4.5 4.4 1.1 6.2L12 17.3l-5.6 2.9 1.1-6.2L3 9.6l6.2-.9Z"/>"#
            }
            "history" => r#"<path d="M3 4v5h5M3.6 9a8.5 8.5 0 1 1-.1 6"/><path d="M12 7v5l3 2"/>"#,
            "computer" => {
                r#"<rect x="3" y="4" width="18" height="13" rx="2"/><path d="M8 21h8M12 17v4"/>"#
            }
            "server" => {
                r#"<rect x="4" y="3" width="16" height="7" rx="2"/><rect x="4" y="14" width="16" height="7" rx="2"/><path d="M8 6.5h.01M8 17.5h.01M12 6.5h5M12 17.5h5"/>"#
            }
            "serverSolid" => {
                r#"<path fill="black" stroke="none" fill-rule="evenodd" d="M4 2.5h16a2 2 0 0 1 2 2v5a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2v-5a2 2 0 0 1 2-2Zm1.5 3v2.5H8V5.5H5.5Zm7 1v1.5h6V6.5h-6ZM4 13h16a2 2 0 0 1 2 2v5a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2v-5a2 2 0 0 1 2-2Zm1.5 3v2.5H8V16H5.5Zm7 1v1.5h6V17h-6Z"/>"#
            }
            "lockSolid" => {
                r#"<path d="M7 10V7a5 5 0 0 1 10 0v3" stroke-width="2.6"/><path fill="black" stroke="none" fill-rule="evenodd" d="M5 9h14a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-9a2 2 0 0 1 2-2Zm5.75 4v5h2.5v-5h-2.5Z"/>"#
            }
            "network" => {
                r#"<rect x="9" y="2" width="6" height="6" rx="1.2"/><rect x="3" y="16" width="6" height="6" rx="1.2"/><rect x="15" y="16" width="6" height="6" rx="1.2"/><path d="M12 8v4M6 16v-4h12v4"/>"#
            }
            "files" => {
                r#"<path d="M4 5a2 2 0 0 1 2-2h4l2 3h6a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2Z"/>"#
            }
            "file" => r#"<path d="M6 3h8l4 4v14H6Z"/><path d="M14 3v5h5"/>"#,
            "filePlus" => {
                r#"<path d="M4 4h9l4 4v12H4Z"/><path d="M13 4v4h4"/><path d="M17.5 12.5v7M14 16h7"/>"#
            }
            "folderPlus" => {
                r#"<path d="M3 6a2 2 0 0 1 2-2h4l2 3h8a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2Z"/><path d="M9 14h6M12 11v6"/>"#
            }
            "edit" => {
                r#"<path d="m14.5 5.5 4 4M4 20l3.5-.7L19 7.8a2.1 2.1 0 0 0-3-3L4.7 16.2Z"/><path d="m13.8 6.2 4 4"/>"#
            }
            "save" => r#"<path d="M5 4h12l2 2v14H5Z"/><path d="M8 4v6h8V4M8 20v-6h8v6"/>"#,
            "check" => r#"<path d="m5 12 4 4L19 6"/>"#,
            "checkCircle" => {
                r#"<circle cx="12" cy="12" r="8.5"/><path d="m8.3 12.1 2.5 2.5 5-5.2"/>"#
            }
            "alertCircle" => r#"<circle cx="12" cy="12" r="8.5"/><path d="M12 7.5v6M12 17h.01"/>"#,
            "alertTriangle" => {
                r#"<path d="M10.3 4.4a2 2 0 0 1 3.4 0l8 13.2a2 2 0 0 1-1.7 3H4a2 2 0 0 1-1.7-3Z"/><path d="M12 9v4.5M12 17h.01"/>"#
            }
            "copy" => {
                r#"<rect x="8" y="8" width="11" height="11" rx="2"/><path d="M16 8V6a2 2 0 0 0-2-2H6a2 2 0 0 0-2 2v8a2 2 0 0 0 2 2h2"/>"#
            }
            "upload" => r#"<path d="M12 16V4M7 9l5-5 5 5"/><path d="M5 14v5h14v-5"/>"#,
            "download" => r#"<path d="M12 4v12M7 11l5 5 5-5"/><path d="M5 19h14"/>"#,
            "key" => r#"<circle cx="8" cy="12" r="4"/><path d="M12 12h9M17 12v3M20 12v2"/>"#,
            "lock" => {
                r#"<rect x="5" y="10" width="14" height="11" rx="2"/><path d="M8 10V7a4 4 0 0 1 8 0v3M12 14v3"/>"#
            }
            "logout" => {
                r#"<path d="M9 4H5a2 2 0 0 0-2 2v12a2 2 0 0 0 2 2h4M9 12h12m-4-4 4 4-4 4"/>"#
            }
            "trash" => r#"<path d="M4 7h16M9 7V4h6v3M7 7l1 14h8l1-14M10 11v6M14 11v6"/>"#,
            "clear" => r#"<path d="m15 4 5 5-9 9H6l-2-2Z"/><path d="m12 17 3 3M4 20h16"/>"#,
            "back" => r#"<path d="m15 6-6 6 6 6"/>"#,
            "forward" => r#"<path d="m9 6 6 6-6 6"/>"#,
            "chevronDown" => r#"<path d="m6 9 6 6 6-6"/>"#,
            "refresh" => r#"<path d="M19 7v5h-5"/><path d="M18 12a6 6 0 1 0-1.8 4.3"/>"#,
            "spinner" => r#"<path stroke-width="3" d="M12 3a9 9 0 1 1-9 9"/>"#,
            "sync" => {
                r#"<path d="M4 10a8 8 0 0 1 14-4" stroke-width="3"/><path d="m21 7-6-5v10Z" fill="black" stroke="none"/><path d="M20 14a8 8 0 0 1-14 4" stroke-width="3"/><path d="m3 17 6-5v10Z" fill="black" stroke="none"/>"#
            }
            "search" => r#"<circle cx="11" cy="11" r="6.5"/><path d="m16 16 4 4"/>"#,
            "connect" => {
                r#"<path d="M10 13a5 5 0 0 0 7 .1l3-3a5 5 0 0 0-7.1-7.1l-1.7 1.7"/><path d="M14 11a5 5 0 0 0-7-.1l-3 3a5 5 0 0 0 7.1 7.1l1.7-1.7"/>"#
            }
            "disconnect" => {
                r#"<path d="M8.5 8.5 6 6a3.5 3.5 0 0 0-5 5l3 3a3.5 3.5 0 0 0 5 0l1-1"/><path d="m15.5 15.5 2.5 2.5a3.5 3.5 0 0 0 5-5l-3-3a3.5 3.5 0 0 0-5 0l-1 1M4 20 20 4"/>"#
            }
            "settings" => {
                r#"<circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.7 1.7 0 0 0 .3 1.9l.1.1-2.8 2.8-.1-.1a1.7 1.7 0 0 0-1.9-.3 1.7 1.7 0 0 0-1 1.6v.2h-4V21a1.7 1.7 0 0 0-1-1.6 1.7 1.7 0 0 0-1.9.3l-.1.1L4.2 17l.1-.1a1.7 1.7 0 0 0 .3-1.9A1.7 1.7 0 0 0 3 14H2.8v-4H3a1.7 1.7 0 0 0 1.6-1 1.7 1.7 0 0 0-.3-1.9L4.2 7 7 4.2l.1.1A1.7 1.7 0 0 0 9 4.6 1.7 1.7 0 0 0 10 3v-.2h4V3a1.7 1.7 0 0 0 1 1.6 1.7 1.7 0 0 0 1.9-.3l.1-.1L19.8 7l-.1.1a1.7 1.7 0 0 0-.3 1.9 1.7 1.7 0 0 0 1.6 1h.2v4H21a1.7 1.7 0 0 0-1.6 1Z"/>"#
            }
            "help" => {
                r#"<circle cx="12" cy="12" r="9"/><path d="M9.8 9a2.4 2.4 0 1 1 3.4 2.2c-.8.4-1.2.9-1.2 1.8M12 17h.01"/>"#
            }
            "splitHorizontal" => {
                r#"<rect x="3" y="4" width="18" height="16" rx="2"/><path d="M12 4v16"/>"#
            }
            "splitVertical" => {
                r#"<rect x="3" y="4" width="18" height="16" rx="2"/><path d="M3 12h18"/>"#
            }
            "menu" => r#"<path d="M6 8h12M6 12h12M6 16h12"/>"#,
            "pin" => r#"<path d="M8 4h8l-1 6 3 3v2H6v-2l3-3Z"/><path d="M12 15v6"/>"#,
            "pictureInPicture" => {
                r#"<path stroke-width="2.1" d="M10.6 18.5H6.8A4.8 4.8 0 0 1 2 13.7V9a4.8 4.8 0 0 1 4.8-4.8h8A4.8 4.8 0 0 1 19.6 9v1.6"/><rect x="14" y="14" width="8" height="6" rx="1.5" stroke-width="2"/><path d="m6.7 8.5 4.6 4.6m0-4v4h-4"/>"#
            }
            "exitPictureInPicture" => {
                r#"<path stroke-width="2.1" d="M10.6 18.5H6.8A4.8 4.8 0 0 1 2 13.7V9a4.8 4.8 0 0 1 4.8-4.8h8A4.8 4.8 0 0 1 19.6 9v1.6"/><rect x="14" y="14" width="8" height="6" rx="1.5" stroke-width="2"/><path d="M11.3 13.1 6.7 8.5m0 4v-4h4"/>"#
            }
            "locate" => {
                r#"<circle cx="12" cy="12" r="7"/><circle cx="12" cy="12" r="2" fill="black" stroke="none"/><path d="M12 2v3m0 14v3M2 12h3m14 0h3"/>"#
            }
            "windowMinimize" => r#"<path d="M5 12h14"/>"#,
            "windowMaximize" => r#"<rect x="5" y="5" width="14" height="14" rx="1"/>"#,
            "windowRestore" => {
                r#"<rect x="4" y="8" width="12" height="12" rx="1"/><path d="M8 8V4h12v12h-4"/>"#
            }
            "close" => r#"<path d="m6 6 12 12M18 6 6 18"/>"#,
            "more" => {
                r#"<circle cx="5" cy="12" r="1" fill="black"/><circle cx="12" cy="12" r="1" fill="black"/><circle cx="19" cy="12" r="1" fill="black"/>"#
            }
            "eye" => {
                r#"<path d="M2.5 12s3.5-6 9.5-6 9.5 6 9.5 6-3.5 6-9.5 6-9.5-6-9.5-6Z"/><circle cx="12" cy="12" r="2.5"/>"#
            }
            "eyeOff" => {
                r#"<path d="m4 4 16 16M10.6 6.2A10.4 10.4 0 0 1 12 6c6 0 9.5 6 9.5 6a15.8 15.8 0 0 1-2.2 2.8M6.6 6.7C4 8.3 2.5 12 2.5 12s3.5 6 9.5 6c1.4 0 2.7-.3 3.8-.8M9.9 9.9a3 3 0 0 0 4.2 4.2"/>"#
            }
            _ => return Ok(None),
        };
        Ok(Some(Cow::Owned(format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="24" height="24" fill="none" stroke="black" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round">{body}</svg>"#).into_bytes())))
    }
    fn list(&self, _: &str) -> anyhow::Result<Vec<SharedString>> {
        Ok(Vec::new())
    }
}
