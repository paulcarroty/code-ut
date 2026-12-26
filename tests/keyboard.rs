use i_slint_core::input::{InternalKeyEvent, KeyEventType};
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{Platform, PlatformError, WindowAdapter, WindowEvent};
use slint::ComponentHandle;
use std::cell::RefCell;
use std::rc::Rc;

#[path = "../src/maliit/dispatch.rs"]
mod dispatch;

slint::slint! {
    #[edition = "1.19"]
    import { KeyboardInput } from "../ui/keyboard-input.slint";

    export component TestWindow inherits Window {
        width: 100px;
        height: 100px;
        out property <bool> focused: keyboard.focused;
        out property <bool> terminal-focused: terminal.focused;
        callback key(string, bool, bool) -> bool;
        callback committed(string);
        callback terminal-committed(string);
        out property <string> field-text: field.text;
        public function focus-input() { keyboard.focus-input(); }
        public function focus-terminal() { terminal.focus-input(); }
        public function focus-field() { field.focus(); }
        public function focus-secret() { secret.focus(); }
        keyboard := KeyboardInput {
            key(text, ctrl, shift) => { return root.key(text, ctrl, shift); }
            committed(text) => { root.committed(text); }
        }
        terminal := KeyboardInput {
            key(text, ctrl, shift) => { return true; }
            committed(text) => { root.terminal-committed(text); }
        }
        field := TextInput { text: ""; }
        secret := TextInput { text: "private"; input-type: InputType.password; }
    }
}

struct TestPlatform(Rc<MinimalSoftwareWindow>, Rc<RefCell<String>>);

impl Platform for TestPlatform {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        Ok(self.0.clone())
    }

    fn set_clipboard_text(&self, text: &str, _: slint::platform::Clipboard) {
        *self.1.borrow_mut() = text.into();
    }

    fn clipboard_text(&self, _: slint::platform::Clipboard) -> Option<String> {
        Some(self.1.borrow().clone())
    }
}

#[test]
fn keyboard_focus_keys_and_composition() {
    let window = MinimalSoftwareWindow::new(RepaintBufferType::ReusedBuffer);
    window.set_size(slint::PhysicalSize::new(100, 100));
    let clipboard = Rc::new(RefCell::new("clipboard".to_string()));
    slint::platform::set_platform(Box::new(TestPlatform(window.clone(), clipboard.clone())))
        .unwrap();
    let ui = TestWindow::new().unwrap();
    ui.show().unwrap();
    ui.invoke_focus_input();
    assert!(ui.get_focused());

    let keys = Rc::new(RefCell::new(Vec::new()));
    let seen_keys = keys.clone();
    ui.on_key(move |text, ctrl, shift| {
        seen_keys.borrow_mut().push((text.to_string(), ctrl, shift));
        true
    });
    let commits = Rc::new(RefCell::new(Vec::new()));
    let seen_commits = commits.clone();
    ui.on_committed(move |text| seen_commits.borrow_mut().push(text.to_string()));

    ui.window()
        .dispatch_event(WindowEvent::KeyPressed { text: "a".into() });
    ui.window().dispatch_event(WindowEvent::KeyPressed {
        text: "\u{8}".into(),
    });
    assert_eq!(
        &*keys.borrow(),
        &[("a".into(), false, false), ("\u{8}".into(), false, false)]
    );
    assert!(commits.borrow().is_empty());

    let mut shortcut = InternalKeyEvent {
        event_type: KeyEventType::KeyPressed,
        ..Default::default()
    };
    shortcut.key_event.text = "v".into();
    shortcut.key_event.modifiers.control = true;
    dispatch::dispatch(ui.window(), shortcut);
    assert_eq!(keys.borrow().last().unwrap(), &("v".into(), true, false));
    assert_eq!(keys.borrow().len(), 3);
    assert!(commits.borrow().is_empty());
    ui.window()
        .dispatch_event(WindowEvent::KeyPressed { text: "b".into() });
    assert_eq!(keys.borrow().last().unwrap(), &("b".into(), false, false));

    let preedit = InternalKeyEvent {
        event_type: KeyEventType::UpdateComposition,
        preedit_text: "he".into(),
        ..Default::default()
    };
    ui.window().dispatch_event(WindowEvent::internal(preedit));
    assert!(commits.borrow().is_empty());
    for text in ["hello", " 🌍", "\nnext"] {
        let mut key_event = i_slint_core::input::KeyEvent::default();
        key_event.text = text.into();
        let event = InternalKeyEvent {
            event_type: KeyEventType::CommitComposition,
            key_event,
            ..Default::default()
        };
        ui.window().dispatch_event(WindowEvent::internal(event));
    }
    assert_eq!(&*commits.borrow(), &["hello", " 🌍", "\nnext"]);

    let terminal_commits = Rc::new(RefCell::new(Vec::new()));
    let seen_terminal = terminal_commits.clone();
    ui.on_terminal_committed(move |text| seen_terminal.borrow_mut().push(text.to_string()));
    ui.invoke_focus_terminal();
    assert!(!ui.get_focused());
    assert!(ui.get_terminal_focused());
    let mut event = InternalKeyEvent {
        event_type: KeyEventType::CommitComposition,
        ..Default::default()
    };
    event.key_event.text = "ls".into();
    ui.window().dispatch_event(WindowEvent::internal(event));
    assert_eq!(&*terminal_commits.borrow(), &["ls"]);
    assert_eq!(commits.borrow().len(), 3);

    ui.invoke_focus_field();
    let shortcut = |text: &str| {
        let mut event = InternalKeyEvent {
            event_type: KeyEventType::KeyPressed,
            ..Default::default()
        };
        event.key_event.text = text.into();
        event.key_event.modifiers.control = true;
        dispatch::dispatch(ui.window(), event);
    };
    shortcut("v");
    assert_eq!(ui.get_field_text(), "clipboard");
    ui.invoke_focus_secret();
    shortcut("a");
    shortcut("c");
    assert_eq!(&*clipboard.borrow(), "clipboard");
}
