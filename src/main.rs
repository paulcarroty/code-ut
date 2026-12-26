use slint::ComponentHandle;

mod ai;
mod buffer;
mod content_clipboard;
mod lint;
mod maliit;
mod syntax;
mod term;
mod ui;

slint::include_modules!();

type Win = CodeWindow;

fn debug_keyboard_enabled(value: Option<&std::ffi::OsStr>) -> bool {
    value == Some(std::ffi::OsStr::new("YES"))
}

thread_local! {
    static CLIPBOARD: std::cell::RefCell<Option<arboard::Clipboard>> = const { std::cell::RefCell::new(None) };
}

fn with_clipboard<T>(
    f: impl FnOnce(&mut arboard::Clipboard) -> Result<T, arboard::Error>,
) -> Result<T, arboard::Error> {
    CLIPBOARD.with(|clipboard| {
        let mut clipboard = clipboard.borrow_mut();
        if clipboard.is_none() {
            *clipboard = Some(arboard::Clipboard::new()?);
        }
        f(clipboard.as_mut().expect("clipboard initialized above"))
    })
}

fn copy(text: &str) -> bool {
    match content_clipboard::copy(text) {
        Ok(Some(())) => return true,
        Ok(None) => {}
        Err(error) => {
            eprintln!("Content Hub copy failed: {error}");
            return false;
        }
    }
    copy_platform(text)
}

fn copy_platform(text: &str) -> bool {
    let slint_copy = i_slint_core::context::with_existing_context(|context| {
        context
            .platform()
            .set_clipboard_text(text, i_slint_core::platform::Clipboard::DefaultClipboard);
        context
            .platform()
            .clipboard_text(i_slint_core::platform::Clipboard::DefaultClipboard)
            .as_deref()
            == Some(text)
    });
    if matches!(slint_copy, Ok(true)) {
        return true;
    }
    match with_clipboard(|clipboard| clipboard.set_text(text)) {
        Ok(()) => true,
        Err(error) => {
            eprintln!("Clipboard copy failed: {error}");
            false
        }
    }
}

fn paste() -> Option<String> {
    match content_clipboard::paste() {
        Ok(Some(text)) => return Some(text),
        Ok(None) => {}
        Err(error) => {
            eprintln!("Content Hub paste failed: {error}");
            return None;
        }
    }
    paste_platform()
}

fn paste_platform() -> Option<String> {
    let text = i_slint_core::context::with_existing_context(|context| {
        context
            .platform()
            .clipboard_text(i_slint_core::platform::Clipboard::DefaultClipboard)
    });
    match text {
        Ok(Some(text)) => Some(text),
        Ok(None) => {
            eprintln!("Clipboard paste failed: no text available");
            None
        }
        Err(error) => {
            eprintln!("Clipboard paste failed: {error}");
            None
        }
    }
}

fn main() -> Result<(), slint::PlatformError> {
    let window = Win::new()?;
    window
        .global::<CodeG>()
        .set_debug_kb(debug_keyboard_enabled(
            std::env::var_os("SLINT_KB_DEBUG").as_deref(),
        ));
    ui::HOST
        .set(ui::Host {
            tr: str::to_owned,
            pick_folder: |_, answer| {
                answer(
                    rfd::FileDialog::new()
                        .pick_folder()
                        .map(|path| path.to_string_lossy().into_owned()),
                );
            },
            copy,
            paste,
            net_ok: || true,
        })
        .unwrap_or_else(|_| panic!("editor host was already initialized"));
    ui::wire(&window);
    if std::env::var_os("CODE_UT_MALIIT_DBUS").is_some() {
        eprintln!("Maliit: experimental input bridge enabled");
        maliit::install(&window);
    } else {
        eprintln!("Maliit: experimental input bridge disabled");
    }
    window.global::<CodeG>().invoke_opened();
    let result = window.run();
    ui::stop();
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
    use slint::platform::{Platform, PlatformError, WindowAdapter};
    use std::cell::RefCell;
    use std::rc::Rc;

    #[test]
    fn debug_keyboard_requires_exact_yes() {
        use std::ffi::OsStr;
        assert!(debug_keyboard_enabled(Some(OsStr::new("YES"))));
        for value in [None, Some(""), Some("yes"), Some("NO"), Some("1")] {
            assert!(!debug_keyboard_enabled(value.map(OsStr::new)));
        }
    }

    struct ClipboardPlatform(RefCell<String>);

    impl Platform for ClipboardPlatform {
        fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
            Ok(MinimalSoftwareWindow::new(RepaintBufferType::ReusedBuffer))
        }

        fn set_clipboard_text(&self, text: &str, _: i_slint_core::platform::Clipboard) {
            *self.0.borrow_mut() = text.into();
        }

        fn clipboard_text(&self, clipboard: i_slint_core::platform::Clipboard) -> Option<String> {
            match clipboard {
                i_slint_core::platform::Clipboard::DefaultClipboard => {
                    Some(self.0.borrow().clone())
                }
                _ => None,
            }
        }
    }

    #[test]
    fn copy_and_paste_use_slint_clipboard() {
        let _context = i_slint_core::SlintContext::new(Box::new(ClipboardPlatform(RefCell::new(
            "paste test".into(),
        ))));
        assert_eq!(paste_platform().as_deref(), Some("paste test"));
        assert!(copy_platform("copy test"));
        assert_eq!(paste_platform().as_deref(), Some("copy test"));
    }
}
