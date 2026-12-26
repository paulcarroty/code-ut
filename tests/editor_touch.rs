use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{Platform, PlatformError, PointerEventButton, WindowAdapter, WindowEvent};
use slint::{ComponentHandle, LogicalPosition};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

slint::slint! {
    #[edition = "1.19"]
    import { Editor, CodeG } from "../ui/app.slint";
    export { CodeG }
    export component TestWindow inherits Window {
        width: 300px; height: 200px;
        Editor { width: parent.width; height: parent.height; }
    }
}

struct TestPlatform(Rc<MinimalSoftwareWindow>, Rc<Cell<u64>>);

impl Platform for TestPlatform {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        Ok(self.0.clone())
    }

    fn duration_since_start(&self) -> Duration {
        Duration::from_millis(self.1.get())
    }
}

#[test]
fn long_press_survives_small_finger_movement() {
    let adapter = MinimalSoftwareWindow::new(RepaintBufferType::ReusedBuffer);
    adapter.set_size(slint::PhysicalSize::new(300, 200));
    let clock = Rc::new(Cell::new(0));
    slint::platform::set_platform(Box::new(TestPlatform(adapter.clone(), clock.clone()))).unwrap();
    let ui = TestWindow::new().unwrap();
    ui.show().unwrap();
    adapter.draw_if_needed(|renderer| {
        let mut pixels = vec![slint::Rgb8Pixel::default(); 300 * 200];
        renderer.render(&mut pixels, 300);
    });
    let selected = Rc::new(RefCell::new(Vec::new()));
    let seen = selected.clone();
    ui.global::<CodeG>()
        .on_hold(move |line, col| seen.borrow_mut().push((line, col)));
    let tapped = Rc::new(Cell::new(0));
    let seen_taps = tapped.clone();
    ui.global::<CodeG>()
        .on_tap(move |_, _, _| seen_taps.set(seen_taps.get() + 1));
    let at = LogicalPosition::new(100., 10.);
    ui.window()
        .dispatch_event(WindowEvent::PointerMoved { position: at });
    ui.window().dispatch_event(WindowEvent::PointerPressed {
        position: at,
        button: PointerEventButton::Left,
    });
    ui.window().dispatch_event(WindowEvent::PointerReleased {
        position: at,
        button: PointerEventButton::Left,
    });
    assert_eq!(tapped.get(), 1);
    clock.set(1000);
    slint::platform::update_timers_and_animations();
    ui.window()
        .dispatch_event(WindowEvent::PointerMoved { position: at });
    ui.window().dispatch_event(WindowEvent::PointerPressed {
        position: at,
        button: PointerEventButton::Left,
    });
    slint::platform::update_timers_and_animations();
    ui.window().dispatch_event(WindowEvent::PointerMoved {
        position: LogicalPosition::new(102., 11.),
    });
    slint::platform::update_timers_and_animations();
    clock.set(1120);
    slint::platform::update_timers_and_animations();
    clock.set(1600);
    slint::platform::update_timers_and_animations();
    assert_eq!(selected.borrow().len(), 1);
    ui.window().dispatch_event(WindowEvent::PointerReleased {
        position: at,
        button: PointerEventButton::Left,
    });
    ui.window().dispatch_event(WindowEvent::PointerPressed {
        position: at,
        button: PointerEventButton::Left,
    });
    slint::platform::update_timers_and_animations();
    ui.window().dispatch_event(WindowEvent::PointerMoved {
        position: LogicalPosition::new(130., 10.),
    });
    slint::platform::update_timers_and_animations();
    clock.set(2200);
    slint::platform::update_timers_and_animations();
    assert_eq!(selected.borrow().len(), 1);
}
