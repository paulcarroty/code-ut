use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{Platform, PlatformError, PointerEventButton, WindowAdapter, WindowEvent};
use slint::{ComponentHandle, LogicalPosition};
use std::cell::RefCell;
use std::rc::Rc;

slint::slint! {
    #[edition = "1.19"]
    import { CodeApp, CodeG } from "../ui/app.slint";
    export { CodeG }
    export component TestWindow inherits Window {
        width: 300px; height: 500px;
        CodeApp { width: parent.width; height: parent.height; }
    }
}

struct TestPlatform(Rc<MinimalSoftwareWindow>);

impl Platform for TestPlatform {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        Ok(self.0.clone())
    }
}

fn click(ui: &TestWindow, x: f32, y: f32) {
    let position = LogicalPosition::new(x, y);
    ui.window()
        .dispatch_event(WindowEvent::PointerMoved { position });
    ui.window().dispatch_event(WindowEvent::PointerPressed {
        position,
        button: PointerEventButton::Left,
    });
    ui.window().dispatch_event(WindowEvent::PointerReleased {
        position,
        button: PointerEventButton::Left,
    });
    slint::platform::update_timers_and_animations();
}

fn render(adapter: &MinimalSoftwareWindow) {
    adapter.draw_if_needed(|renderer| {
        let mut pixels = vec![slint::Rgb8Pixel::default(); 300 * 500];
        renderer.render(&mut pixels, 300);
    });
    slint::platform::update_timers_and_animations();
}

#[test]
fn keyboard_strips_remain_available() {
    let adapter = MinimalSoftwareWindow::new(RepaintBufferType::ReusedBuffer);
    adapter.set_size(slint::PhysicalSize::new(300, 500));
    slint::platform::set_platform(Box::new(TestPlatform(adapter.clone()))).unwrap();
    let ui = TestWindow::new().unwrap();
    let g = ui.global::<CodeG>();
    g.set_demo(true);
    g.set_has_doc(true);
    let keys = Rc::new(RefCell::new(Vec::new()));
    let seen = keys.clone();
    g.on_soft_key(move |key| seen.borrow_mut().push(key.to_string()));
    let terminal_keys = Rc::new(RefCell::new(Vec::new()));
    let seen_terminal = terminal_keys.clone();
    g.on_term_key(move |key, _| seen_terminal.borrow_mut().push(key.to_string()));
    ui.show().unwrap();
    render(&adapter);

    click(&ui, 25., 478.);
    assert_eq!(&*keys.borrow(), &["a"]);

    g.set_panel(2);
    render(&adapter);
    click(&ui, 25., 478.);
    assert_eq!(&*terminal_keys.borrow(), &["\u{1b}"]);
    click(&ui, 110., 478.);
    assert!(g.get_term_ctrl());
    click(&ui, 155., 478.);
    assert_eq!(terminal_keys.borrow().last().unwrap(), "\u{f700}");

    g.set_panel(0);
    g.set_naming(1);
    click(&ui, 38., 222.);
    assert_eq!(keys.borrow().len(), 2);
}
