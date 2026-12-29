use i_slint_core::input::{InternalKeyEvent, KeyEventType};
use slint::platform::{Key, WindowEvent};

// Composition events go straight to Slint. For keys, synthesize modifier
// transitions around each event so Slint sees shortcuts as well as text.
pub fn dispatch(window: &slint::Window, event: InternalKeyEvent) {
    if !matches!(
        event.event_type,
        KeyEventType::KeyPressed | KeyEventType::KeyReleased
    ) {
        window.dispatch_event(WindowEvent::internal(event));
        return;
    }

    // Slint derives modifiers from separate key events, not the event's modifier fields.
    let modifiers = event.key_event.modifiers;
    let keys = [
        (modifiers.control, Key::ControlR),
        (modifiers.shift, Key::ShiftR),
        (modifiers.alt, Key::Alt),
        (modifiers.meta, Key::MetaR),
    ];
    for (enabled, key) in &keys {
        if *enabled {
            window.dispatch_event(WindowEvent::KeyPressed {
                text: (*key).into(),
            });
        }
    }
    window.dispatch_event(WindowEvent::internal(event));
    for (enabled, key) in keys.into_iter().rev() {
        if enabled {
            window.dispatch_event(WindowEvent::KeyReleased { text: key.into() });
        }
    }
}
