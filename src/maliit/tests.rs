use super::*;
use std::os::unix::net::UnixStream;
use std::sync::Mutex;
use zbus::zvariant::OwnedValue;

#[test]
fn crate_events_are_translated_for_slint() {
    let text = input_event(InputMethodEvent::Text("é".into())).unwrap();
    assert_eq!(text.event_type, KeyEventType::CommitComposition);
    assert_eq!(text.key_event.text.as_str(), "é");

    for (key, expected) in [(Key::Enter, "\n"), (Key::Backspace, "\u{8}")] {
        for pressed in [true, false] {
            let event = input_event(InputMethodEvent::Key { key, pressed }).unwrap();
            assert_eq!(event.key_event.text.as_str(), expected);
            assert_eq!(
                event.event_type,
                if pressed {
                    KeyEventType::KeyPressed
                } else {
                    KeyEventType::KeyReleased
                }
            );
        }
    }
    assert!(input_event(InputMethodEvent::ImInitiatedHide).is_none());
}

struct Server(Arc<Mutex<Vec<String>>>);

#[zbus::interface(name = "com.meego.inputmethod.uiserver1")]
impl Server {
    #[zbus(name = "activateContext")]
    fn activate(&self) {
        self.0.lock().unwrap().push("activate".into());
    }
    #[zbus(name = "registerAttributeExtension")]
    fn register_attribute_extension(&self, id: i32, file_name: String) {
        self.0
            .lock()
            .unwrap()
            .push(format!("attribute:{id}:{file_name}"));
    }
    #[zbus(name = "setRedirectKeys")]
    fn set_redirect_keys(&self, enabled: bool) {
        self.0.lock().unwrap().push(format!("redirect:{enabled}"));
    }
    #[zbus(name = "setDetectableAutoRepeat")]
    fn set_detectable_auto_repeat(&self, enabled: bool) {
        self.0.lock().unwrap().push(format!("repeat:{enabled}"));
    }
    #[zbus(name = "updateWidgetInformation")]
    fn update(&self, state: HashMap<String, OwnedValue>, _changed: bool) {
        let focus = bool::try_from(state.get("focusState").unwrap()).unwrap();
        let secret = bool::try_from(state.get("hiddenText").unwrap()).unwrap();
        let prediction = bool::try_from(state.get("predictionEnabled").unwrap()).unwrap();
        self.0
            .lock()
            .unwrap()
            .push(format!("{focus}:{secret}:{prediction}"));
    }
    #[zbus(name = "showInputMethod")]
    fn show(&self) {
        self.0.lock().unwrap().push("show".into());
    }
    #[zbus(name = "hideInputMethod")]
    fn hide(&self) {
        self.0.lock().unwrap().push("hide".into());
    }
}

#[test]
fn focus_requests_use_maliit_peer_protocol() {
    let events = Arc::new(Mutex::new(Vec::new()));
    let server_events = events.clone();
    let (server_socket, client_socket) = UnixStream::pair().unwrap();
    let (stop_tx, stop_rx) = mpsc::channel::<()>();
    let (reply_tx, reply_rx) = mpsc::channel();
    let server = std::thread::spawn(move || {
        let connection = Builder::async_io_unix_stream(server_socket.into())
            .server(zbus::Guid::generate())
            .unwrap()
            .p2p()
            .serve_at(SERVER_PATH, Server(server_events))
            .unwrap()
            .build()
            .unwrap();
        stop_rx.recv().unwrap();
        for (method, body) in [
            ("commitString", ("x", 0_i32, 0_i32, -1_i32)),
            ("commitString", ("😀", 0_i32, 0_i32, -1_i32)),
        ] {
            connection
                .call_method(
                    None::<&str>,
                    CLIENT_PATH,
                    Some("com.meego.inputmethod.inputcontext1"),
                    method,
                    &body,
                )
                .unwrap();
        }
        connection
            .call_method(
                None::<&str>,
                CLIENT_PATH,
                Some("com.meego.inputmethod.inputcontext1"),
                "updatePreedit",
                &("test", Vec::<(i32, i32, i32)>::new(), 0_i32, 0_i32, -1_i32),
            )
            .unwrap();
        connection
            .call_method(
                None::<&str>,
                CLIENT_PATH,
                Some("com.meego.inputmethod.inputcontext1"),
                "keyEvent",
                &(6_i32, 0x01000003_i32, 0_i32, "", false, 1_i32, 0_u8),
            )
            .unwrap();
        reply_tx.send(()).unwrap();
        stop_rx.recv().unwrap();
        drop(connection);
    });
    let client = Builder::async_io_unix_stream(client_socket.into())
        .p2p()
        .serve_at(
            CLIENT_PATH,
            InputContext {
                window: Weak::default(),
                generation: Arc::new(AtomicU64::new(0)),
                expected_generation: 0,
            },
        )
        .unwrap()
        .build()
        .unwrap();
    set_focus(&client, true, true).unwrap();
    set_focus(&client, false, false).unwrap();
    assert_eq!(
        &*events.lock().unwrap(),
        &[
            "attribute:0:",
            "activate",
            "true:true:false",
            "show",
            "false:false:false",
            "hide"
        ]
    );
    stop_tx.send(()).unwrap();
    reply_rx
        .recv_timeout(std::time::Duration::from_secs(5))
        .unwrap();
    stop_tx.send(()).unwrap();
    server.join().unwrap();
}
