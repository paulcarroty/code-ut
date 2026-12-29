//! Ubuntu Touch Maliit peer-D-Bus bridge. See `MALIIT.md` for the wire
//! schema, lifecycle, limitations, and framework-independent porting notes.
//! The D-Bus worker never touches Slint widgets directly: it queues input on
//! the UI event loop and rejects events from superseded focus generations.

use crate::{CodeG, Win};
use i_slint_core::input::{InternalKeyEvent, KeyEventType};
use slint::{ComponentHandle, Weak};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc};
use zbus::blocking::{connection::Builder, Connection, Proxy};
use zbus::zvariant::Value;

mod dispatch;
#[cfg(test)]
mod tests;

const CLIENT_PATH: &str = "/com/meego/inputmethod/inputcontext";
const SERVER_PATH: &str = "/com/meego/inputmethod/uiserver1";
const SERVER_IFACE: &str = "com.meego.inputmethod.uiserver1";

pub fn debug_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        std::env::var_os("SLINT_KB_DEBUG").as_deref() == Some(std::ffi::OsStr::new("YES"))
    })
}

macro_rules! debug {
    ($($arg:tt)*) => {
        if debug_enabled() {
            eprintln!($($arg)*);
        }
    };
}

fn translate_key(
    kind: i32,
    key: i32,
    modifiers: i32,
    text: String,
    repeat: bool,
    request: u8,
) -> Option<InternalKeyEvent> {
    // Maliit forwards Qt event types (6 press, 7 release) and Qt key codes.
    // Request 1 is not delivered as a key event by this bridge.
    if request == 1 || (kind != 6 && kind != 7) {
        return None;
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
        // Qt sends an empty text for modified key sequences such as Ctrl+V.
        0x41..=0x5a if text.is_empty() && modifiers & 0x04000000 != 0 => {
            (key as u8 as char).to_ascii_lowercase().to_string()
        }
        _ => text,
    };
    if text.is_empty() {
        return None;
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
    Some(event)
}

struct InputContext {
    window: Weak<Win>,
    // Odd generations represent focus; even generations represent blur.
    // active_generation is the focus request the D-Bus worker is processing.
    generation: Arc<AtomicU64>,
    active_generation: Arc<AtomicU64>,
}

impl InputContext {
    fn send(&self, event: InternalKeyEvent) {
        let generation = self.active_generation.load(Ordering::Acquire);
        if generation % 2 == 0 || self.generation.load(Ordering::Acquire) != generation {
            return;
        }
        // Check again on the UI thread: focus may change while this is queued.
        let current = self.generation.clone();
        if let Err(error) = self.window.upgrade_in_event_loop(move |window| {
            if current.load(Ordering::Acquire) == generation {
                dispatch::dispatch(window.window(), event);
            }
        }) {
            eprintln!("Maliit: cannot deliver input event: {error}");
        }
    }
}

#[zbus::interface(name = "com.meego.inputmethod.inputcontext1")]
impl InputContext {
    // Replacement of text around the cursor requires editor state which this
    // bridge does not expose. Dropping it is safer than inserting at the cursor.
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
        // Formats and cursor position are not applied by this adapter.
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
        if let Some(event) = translate_key(kind, key, modifiers, text, repeat, request) {
            self.send(event);
        }
    }

    #[zbus(name = "activationLostEvent")]
    fn activation_lost_event(&self) {
        debug!("Maliit: server reported activation lost");
    }
    #[zbus(name = "imInitiatedHide")]
    fn im_initiated_hide(&self) {
        debug!("Maliit: server requested keyboard hide");
    }
    #[zbus(name = "updateInputMethodArea")]
    fn update_input_method_area(&self, _x: i32, _y: i32, w: i32, h: i32) {
        debug!("Maliit: input method area {w}x{h}");
    }
    // Compatibility callbacks: accepted, but not applied to the UI.
    #[zbus(name = "setLanguage")]
    fn set_language(&self, _language: String) {}
    #[zbus(name = "setGlobalCorrectionEnabled")]
    fn set_global_correction_enabled(&self, _enabled: bool) {}
    #[zbus(name = "setRedirectKeys")]
    fn set_redirect_keys(&self, _enabled: bool) {}
    #[zbus(name = "setDetectableAutoRepeat")]
    fn set_detectable_auto_repeat(&self, _enabled: bool) {}
    #[zbus(name = "setSelection")]
    fn set_selection(&self, _start: i32, _length: i32) {}
    #[zbus(name = "preeditRectangle")]
    fn preedit_rectangle(&self) -> (bool, i32, i32, i32, i32) {
        // No rectangle or selection is available to the input method.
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
    active_generation: Arc<AtomicU64>,
) -> zbus::Result<Connection> {
    // The session bus only provides an address. Subsequent calls and the
    // exported input context live on a separate peer connection.
    debug!("Maliit: opening session D-Bus");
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
    debug!("Maliit: peer address obtained");
    let connection = Builder::address(address.as_str())?
        .p2p()
        .serve_at(
            CLIENT_PATH,
            InputContext {
                window,
                generation,
                active_generation,
            },
        )?
        .build()?;
    debug!("Maliit: peer connection established");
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
    debug!("Maliit: {method} succeeded");
    Ok(())
}

fn set_focus(connection: &Connection, focused: bool, secret: bool) -> zbus::Result<()> {
    if focused {
        debug!("Maliit: requesting keyboard");
        call(connection, "activateContext", &())?;
    }
    // Widget state and call order follow Ubuntu Touch's GTK Maliit module:
    // https://github.com/TheSittingPenguin96/ut-gtk3-app-template/tree/main/src/gtk-im-maliit
    let mut state = HashMap::new();
    state.insert("focusState", Value::from(focused));
    state.insert("contentType", Value::from(0_i32));
    state.insert("correctionEnabled", Value::from(false));
    state.insert("hiddenText", Value::from(secret));
    state.insert("predictionEnabled", Value::from(false));
    state.insert("autocapitalizationEnabled", Value::from(false));
    state.insert("inputMethodMode", Value::from(0_i32));
    state.insert("visualizationPriority", Value::from(false));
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
    // Blocking D-Bus calls must not block Slint's event loop. Skip queued focus
    // updates superseded before the worker gets to them.
    std::thread::spawn(move || {
        let active_generation = Arc::new(AtomicU64::new(0));
        let mut connection: Option<Connection> = None;
        while let Ok((focused, secret, current)) = rx.recv() {
            if generation.load(Ordering::Acquire) != current {
                continue;
            }
            debug!("Maliit: focus {focused}");
            active_generation.store(current, Ordering::Release);
            if connection.is_none() && focused {
                match connect(weak.clone(), generation.clone(), active_generation.clone()) {
                    Ok(peer) => connection = Some(peer),
                    Err(error) => eprintln!("Maliit: connection failed: {error}"),
                }
            }
            if let Some(peer) = connection.as_ref() {
                if let Err(error) = set_focus(peer, focused, secret) {
                    eprintln!("Maliit: focus update failed: {error}");
                    connection = None;
                }
            }
        }
        if let Some(peer) = connection {
            if let Err(error) = set_focus(&peer, false, false) {
                eprintln!("Maliit: hide failed: {error}");
            }
        }
    });
}
