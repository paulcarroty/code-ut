use crate::{CodeG, Win};
use ::maliit::events::{InputMethodEvent, Key};
use ::maliit::input_method::{InputMethod, WidgetInfo};
use i_slint_core::input::{InternalKeyEvent, KeyEventType};
use slint::{ComponentHandle, Weak};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc};
use zbus::blocking::{connection::Builder, Connection, Proxy};
use zbus::zvariant::Value;

#[cfg(test)]
mod tests;

const CLIENT_PATH: &str = "/com/meego/inputmethod/inputcontext";
const SERVER_PATH: &str = "/com/meego/inputmethod/uiserver1";
const SERVER_IFACE: &str = "com.meego.inputmethod.uiserver1";

struct InputContext {
    window: Weak<Win>,
    generation: Arc<AtomicU64>,
    expected_generation: u64,
}

impl InputContext {
    fn send(&self, event: InternalKeyEvent) {
        let generation = self.expected_generation;
        if generation % 2 == 0 || self.generation.load(Ordering::Acquire) != generation {
            return;
        }
        let current = self.generation.clone();
        if let Err(error) = self.window.upgrade_in_event_loop(move |window| {
            if current.load(Ordering::Acquire) == generation {
                window
                    .window()
                    .dispatch_event(slint::platform::WindowEvent::internal(event));
            }
        }) {
            eprintln!("Maliit: cannot deliver input event: {error}");
        }
    }
}

#[zbus::interface(name = "com.meego.inputmethod.inputcontext1")]
impl InputContext {
    #[zbus(name = "commitString")]
    fn commit_string(
        &self,
        text: String,
        replacement_start: i32,
        replacement_length: i32,
        _cursor: i32,
    ) {
        if replacement_start != 0 || replacement_length != 0 {
            eprintln!("Maliit: surrounding-text replacement is not supported");
            return;
        }
        let mut event = InternalKeyEvent {
            event_type: KeyEventType::CommitComposition,
            ..Default::default()
        };
        event.key_event.text = text.into();
        self.send(event);
    }

    #[zbus(name = "updatePreedit")]
    fn update_preedit(
        &self,
        text: String,
        _formats: Vec<(i32, i32, i32)>,
        replacement_start: i32,
        replacement_length: i32,
        _cursor: i32,
    ) {
        if replacement_start != 0 || replacement_length != 0 {
            eprintln!("Maliit: preedit surrounding-text replacement is not supported");
            return;
        }
        self.send(InternalKeyEvent {
            event_type: KeyEventType::UpdateComposition,
            preedit_text: text.into(),
            ..Default::default()
        });
    }

    #[zbus(name = "keyEvent")]
    fn key_event(
        &self,
        kind: i32,
        key: i32,
        modifiers: i32,
        text: String,
        repeat: bool,
        _count: i32,
        request: u8,
    ) {
        if request == 1 || (kind != 6 && kind != 7) {
            return;
        }
        let text = match key {
            0x01000000 => "\u{1b}".to_owned(),
            0x01000001 => "\t".to_owned(),
            0x01000003 => "\u{8}".to_owned(),
            0x01000004 | 0x01000005 => "\n".to_owned(),
            0x01000007 => "\u{7f}".to_owned(),
            0x01000010 => "\u{f729}".to_owned(),
            0x01000011 => "\u{f72b}".to_owned(),
            0x01000012 => "\u{f702}".to_owned(),
            0x01000013 => "\u{f700}".to_owned(),
            0x01000014 => "\u{f703}".to_owned(),
            0x01000015 => "\u{f701}".to_owned(),
            _ => text,
        };
        if text.is_empty() {
            return;
        }
        let mut event = InternalKeyEvent {
            event_type: if kind == 6 {
                KeyEventType::KeyPressed
            } else {
                KeyEventType::KeyReleased
            },
            ..Default::default()
        };
        event.key_event.text = text.into();
        event.key_event.repeat = repeat;
        event.key_event.modifiers.shift = modifiers & 0x02000000 != 0;
        event.key_event.modifiers.control = modifiers & 0x04000000 != 0;
        event.key_event.modifiers.alt = modifiers & 0x08000000 != 0;
        event.key_event.modifiers.meta = modifiers & 0x10000000 != 0;
        self.send(event);
    }

    #[zbus(name = "activationLostEvent")]
    fn activation_lost_event(&self) {}
    #[zbus(name = "imInitiatedHide")]
    fn im_initiated_hide(&self) {}
    #[zbus(name = "updateInputMethodArea")]
    fn update_input_method_area(&self, _x: i32, _y: i32, _w: i32, _h: i32) {}
    #[zbus(name = "setLanguage")]
    fn set_language(&self, _language: String) {}
    #[zbus(name = "setGlobalCorrectionEnabled")]
    fn set_global_correction_enabled(&self, _enabled: bool) {}
    #[zbus(name = "setRedirectKeys")]
    fn set_redirect_keys(&self, _enabled: bool) {}
    #[zbus(name = "setDetectableAutoRepeat")]
    fn set_detectable_auto_repeat(&self, _enabled: bool) {}
    #[zbus(name = "preeditRectangle")]
    fn preedit_rectangle(&self) -> (bool, i32, i32, i32, i32) {
        (false, 0, 0, 0, 0)
    }
    #[zbus(name = "selection")]
    fn selection(&self) -> (bool, String) {
        (false, String::new())
    }
}

fn connect(
    window: Weak<Win>,
    generation: Arc<AtomicU64>,
    expected_generation: u64,
) -> zbus::Result<Connection> {
    eprintln!("Maliit: opening session D-Bus");
    let session = Connection::session()?;
    let proxy = Proxy::new(
        &session,
        "org.maliit.server",
        "/org/maliit/server/address",
        "org.maliit.Server.Address",
    )?;
    let address: String = proxy.get_property("address").map_err(|error| {
        eprintln!("Maliit: could not read org.maliit.Server.Address.address: {error}");
        error
    })?;
    eprintln!("Maliit: peer address obtained");
    let connection = Builder::address(address.as_str())?
        .p2p()
        .serve_at(
            CLIENT_PATH,
            InputContext {
                window,
                generation,
                expected_generation,
            },
        )?
        .build()?;
    eprintln!("Maliit: peer connection established");
    Ok(connection)
}

fn call<B: serde::Serialize + zbus::zvariant::DynamicType>(
    connection: &Connection,
    method: &str,
    body: &B,
) -> zbus::Result<()> {
    connection
        .call_method(None::<&str>, SERVER_PATH, Some(SERVER_IFACE), method, body)
        .map_err(|error| {
            eprintln!("Maliit: {method} failed: {error}");
            error
        })?;
    eprintln!("Maliit: {method} succeeded");
    Ok(())
}

fn set_focus(connection: &Connection, focused: bool, secret: bool) -> zbus::Result<()> {
    if focused {
        call(
            connection,
            "registerAttributeExtension",
            &(0_i32, String::new()),
        )?;
        eprintln!("Maliit: requesting keyboard");
        call(connection, "activateContext", &())?;
    }
    let mut state = HashMap::new();
    state.insert("focusState", Value::from(focused));
    state.insert("contentType", Value::from(0_i32));
    state.insert("hiddenText", Value::from(secret));
    state.insert("predictionEnabled", Value::from(false));
    state.insert("autocapitalizationEnabled", Value::from(false));
    state.insert("toolbarId", Value::from(0_i32));
    state.insert("surroundingText", Value::from(""));
    state.insert("cursorPosition", Value::from(0_i32));
    state.insert("anchorPosition", Value::from(0_i32));
    state.insert("hasSelection", Value::from(false));
    state.insert("enterKeyType", Value::from(1_i32));
    state.insert("maliit-inputmethod-hints", Value::from(0_i32));
    state.insert("winId", Value::from(0_u64));
    call(connection, "updateWidgetInformation", &(state, true))?;
    call(
        connection,
        if focused {
            "showInputMethod"
        } else {
            "hideInputMethod"
        },
        &(),
    )
}

fn input_event(event: InputMethodEvent) -> Option<InternalKeyEvent> {
    let mut result = InternalKeyEvent::default();
    match event {
        InputMethodEvent::Text(text) => {
            result.event_type = KeyEventType::CommitComposition;
            result.key_event.text = text.into();
        }
        InputMethodEvent::Key { key, pressed } => {
            result.event_type = if pressed {
                KeyEventType::KeyPressed
            } else {
                KeyEventType::KeyReleased
            };
            result.key_event.text = match key {
                Key::Enter => "\n",
                Key::Backspace => "\u{8}",
            }
            .into();
        }
        InputMethodEvent::AreaChanged(..)
        | InputMethodEvent::ImInitiatedHide
        | InputMethodEvent::ActivationLost => return None,
    }
    Some(result)
}

enum ActiveInput {
    Ordinary(InputMethod),
    Secret(Connection),
}

impl ActiveInput {
    fn hide(&mut self) -> Result<(), String> {
        match self {
            Self::Ordinary(input) => {
                let update = input.update_widget_information(&WidgetInfo::default(), true);
                let hide = input.hide();
                input.clear_event_handlers();
                update.and(hide).map_err(|error| error.to_string())
            }
            Self::Secret(connection) => {
                set_focus(connection, false, true).map_err(|error| error.to_string())
            }
        }
    }
}

pub fn install(window: &Win) {
    let (tx, rx) = mpsc::channel::<(bool, bool, u64)>();
    let generation = Arc::new(AtomicU64::new(0));
    let state = generation.clone();
    window
        .global::<CodeG>()
        .on_input_focus(move |focused, secret| {
            let old = state.load(Ordering::Relaxed);
            let next = if focused {
                (old + 1) | 1
            } else {
                (old + 2) & !1
            };
            state.store(next, Ordering::Release);
            if let Err(error) = tx.send((focused, secret, next)) {
                eprintln!("Maliit: input focus delivery failed: {error}");
            }
        });
    let weak = window.as_weak();
    std::thread::spawn(move || {
        let mut active: Option<ActiveInput> = None;
        while let Ok((focused, secret, current)) = rx.recv() {
            if generation.load(Ordering::Acquire) != current {
                continue;
            }
            if let Some(mut previous) = active.take() {
                if let Err(error) = previous.hide() {
                    eprintln!("Maliit: hide failed: {error}");
                }
            }
            if !focused {
                continue;
            }
            if secret {
                match connect(weak.clone(), generation.clone(), current).and_then(|connection| {
                    set_focus(&connection, true, true)?;
                    Ok(connection)
                }) {
                    Ok(connection) => active = Some(ActiveInput::Secret(connection)),
                    Err(error) => eprintln!("Maliit: secret field activation failed: {error}"),
                }
                continue;
            }
            let context = InputContext {
                window: weak.clone(),
                generation: generation.clone(),
                expected_generation: current,
            };
            let result = InputMethod::new().and_then(|mut input| {
                input.add_event_handler(move |event| {
                    if let Some(event) = input_event(event) {
                        context.send(event);
                    }
                })?;
                if let Err(error) = input.show_with_info(&WidgetInfo {
                    focus_state: true,
                    prediction_enabled: false,
                    ..WidgetInfo::default()
                }) {
                    input.clear_event_handlers();
                    return Err(error);
                }
                Ok(input)
            });
            match result {
                Ok(input) => {
                    eprintln!("Maliit: crate requested keyboard");
                    active = Some(ActiveInput::Ordinary(input));
                }
                Err(error) => eprintln!("Maliit: crate activation failed: {error}"),
            }
        }
        if let Some(mut input) = active {
            if let Err(error) = input.hide() {
                eprintln!("Maliit: hide failed: {error}");
            }
        }
    });
}
