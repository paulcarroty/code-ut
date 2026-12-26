use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{Platform, PlatformError, PointerEventButton, WindowAdapter, WindowEvent};
use slint::{ComponentHandle, LogicalPosition};
use std::cell::{Cell, RefCell};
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
fn debug_strips_are_optional_and_terminal_reclaims_space() {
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
    let rows = Rc::new(Cell::new(0));
    let seen_rows = rows.clone();
    g.on_term_size(move |_, height| seen_rows.set(height));
    let terminal_keys = Rc::new(RefCell::new(Vec::new()));
    let seen_terminal = terminal_keys.clone();
    g.on_term_key(move |key, _| seen_terminal.borrow_mut().push(key.to_string()));
    ui.show().unwrap();
    render(&adapter);

    click(&ui, 25., 478.);
    assert!(keys.borrow().is_empty());
    g.set_debug_kb(true);
    click(&ui, 25., 478.);
    assert_eq!(&*keys.borrow(), &["a"]);

    g.set_panel(2);
    render(&adapter);
    let with_strip = rows.get();
    click(&ui, 25., 478.);
    assert_eq!(&*terminal_keys.borrow(), &["\u{1b}"]);
    g.set_debug_kb(false);
    render(&adapter);
    assert!(
        rows.get() > with_strip,
        "without strip: {}, with strip: {with_strip}",
        rows.get()
    );
    click(&ui, 25., 478.);
    assert_eq!(terminal_keys.borrow().len(), 1);

    g.set_panel(0);
    g.set_naming(1);
    click(&ui, 38., 222.);
    assert_eq!(keys.borrow().len(), 1);
    g.set_debug_kb(true);
    click(&ui, 38., 222.);
    assert_eq!(keys.borrow().len(), 2);
}
