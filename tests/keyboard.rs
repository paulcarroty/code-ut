use i_slint_core::input::{InternalKeyEvent, KeyEventType};
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{Platform, PlatformError, WindowAdapter, WindowEvent};
use slint::ComponentHandle;
use std::cell::RefCell;
use std::rc::Rc;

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
        public function focus-input() { keyboard.focus-input(); }
        public function focus-terminal() { terminal.focus-input(); }
        keyboard := KeyboardInput {
            key(text, ctrl, shift) => { return root.key(text, ctrl, shift); }
            committed(text) => { root.committed(text); }
        }
        terminal := KeyboardInput {
            key(text, ctrl, shift) => { return true; }
            committed(text) => { root.terminal-committed(text); }
        }
    }
}

struct TestPlatform(Rc<MinimalSoftwareWindow>);

impl Platform for TestPlatform {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        Ok(self.0.clone())
    }
}

#[test]
fn keyboard_focus_keys_and_composition() {
    let window = MinimalSoftwareWindow::new(RepaintBufferType::ReusedBuffer);
    window.set_size(slint::PhysicalSize::new(100, 100));
    slint::platform::set_platform(Box::new(TestPlatform(window.clone()))).unwrap();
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
}
