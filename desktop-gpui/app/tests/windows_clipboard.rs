//! Must be a dedicated test executable. Changing stations is process-wide.
//! cargo test --locked -p qterm-desktop --test windows_clipboard -- --ignored
#![cfg(windows)]

use arboard::{Clipboard, ImageData};
use gpui::ClipboardItem;
use qterm_clipboard::NativeClipboardPayloadSource;
use qterm_core::ports::terminal_staging::{ClipboardPayload, ClipboardPayloadSource};
use std::{borrow::Cow, io::Error, mem::size_of, ptr::null};
use windows_sys::Win32::{
    Foundation::GENERIC_ALL,
    System::StationsAndDesktops::{
        CreateDesktopW, CreateWindowStationW, GetProcessWindowStation, GetUserObjectInformationW,
        SetProcessWindowStation, SetThreadDesktop, UOI_FLAGS, UOI_NAME, USEROBJECTFLAGS,
    },
    UI::WindowsAndMessaging::{CWF_CREATE_ONLY, WSF_VISIBLE},
};

struct PrivateStation(Vec<u16>);

impl PrivateStation {
    fn create() -> Self {
        let name: Vec<_> = format!("qterm-{}\0", uuid::Uuid::new_v4())
            .encode_utf16()
            .collect();
        // SAFETY: create a fresh, non-inheritable object. Do not restore the
        // interactive station, even on failure. The test process owns both
        // handles until exit, including while background tasks shut down.
        unsafe {
            let station = CreateWindowStationW(name.as_ptr(), CWF_CREATE_ONLY, GENERIC_ALL, null());
            assert!(
                !station.is_null(),
                "create station: {}",
                Error::last_os_error()
            );
            assert_ne!(
                SetProcessWindowStation(station),
                0,
                "set station: {}",
                Error::last_os_error()
            );
            let desktop = CreateDesktopW(
                windows_sys::w!("Private"),
                null(),
                null(),
                0,
                GENERIC_ALL,
                null(),
            );
            assert!(
                !desktop.is_null(),
                "create desktop: {}",
                Error::last_os_error()
            );
            assert_ne!(
                SetThreadDesktop(desktop),
                0,
                "set desktop: {}",
                Error::last_os_error()
            );
        }
        let station = Self(name);
        station.verify();
        station
    }

    fn verify(&self) {
        let mut name = [0u16; 96];
        let mut flags = USEROBJECTFLAGS::default();
        let mut length = 0;
        // SAFETY: the output buffers and lengths passed here describe the
        // local variables above. Reject an unrecognized or visible station
        // before even initializing either clipboard backend.
        unsafe {
            let station = GetProcessWindowStation();
            assert!(!station.is_null());
            assert_ne!(
                GetUserObjectInformationW(
                    station,
                    UOI_NAME,
                    name.as_mut_ptr().cast(),
                    size_of_val(&name) as u32,
                    &mut length
                ),
                0
            );
            assert_eq!(length as usize, self.0.len() * 2);
            assert_eq!(&name[..self.0.len()], &self.0);
            assert_ne!(
                GetUserObjectInformationW(
                    station,
                    UOI_FLAGS,
                    (&raw mut flags).cast(),
                    size_of::<USEROBJECTFLAGS>() as u32,
                    &mut length
                ),
                0
            );
            assert_eq!(flags.dwFlags & WSF_VISIBLE as u32, 0);
        }
    }
}

#[test]
#[ignore = "Windows private window station only. Run this executable by itself."]
fn isolated_clipboard_round_trips_gpui_text_and_staging_files_and_pixels() {
    let station = PrivateStation::create();
    let root = tempfile::tempdir().unwrap();
    let source = NativeClipboardPayloadSource::new(root.path().join("images"));
    let platform = gpui_platform::current_platform(true);
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    let read = || {
        station.verify();
        runtime.block_on(source.read_payload()).unwrap()
    };
    station.verify();
    let mut clipboard = Clipboard::new().unwrap();
    for value in ["中文 e\u{301} 🚀".to_owned(), "x".repeat(1024 * 1024)] {
        station.verify();
        platform.write_to_clipboard(ClipboardItem::new_string(value.clone()));
        assert!(clipboard.get_text().unwrap() == value);
        assert!(read() == ClipboardPayload::Text(value));
    }
    let text = "独立来源 😀";
    clipboard.set_text(text).unwrap();
    assert_eq!(
        platform.read_from_clipboard().unwrap().text().as_deref(),
        Some(text)
    );
    let file = root.path().join("two words 中文.txt");
    std::fs::write(&file, b"fixture").unwrap();
    clipboard.set().file_list(&[&file]).unwrap();
    let ClipboardPayload::Entries(files) = read() else {
        panic!("file list lost")
    };
    assert_eq!(files.len(), 1);
    assert_eq!(
        files[0].path.canonicalize().unwrap(),
        file.canonicalize().unwrap()
    );
    assert!(!files[0].cleanup_after);
    clipboard
        .set_image(ImageData {
            width: 2,
            height: 1,
            bytes: Cow::Borrowed(&[255, 0, 0, 255, 0, 129, 222, 255]),
        })
        .unwrap();
    let ClipboardPayload::Entries(images) = read() else {
        panic!("image lost")
    };
    assert_eq!(images.len(), 1);
    assert!(images[0].cleanup_after);
    assert!(images[0].path.starts_with(root.path()));
    let pixels = image::open(&images[0].path).unwrap().to_rgba8();
    assert_eq!(pixels.dimensions(), (2, 1));
    assert_eq!(pixels.as_raw(), &[255, 0, 0, 255, 0, 129, 222, 255]);
    station.verify();
    clipboard.clear().unwrap();
    assert_eq!(read(), ClipboardPayload::Empty);
    assert!(platform.read_from_clipboard().is_none());
}
