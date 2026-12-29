use super::*;
use std::os::unix::net::UnixStream;
use std::sync::Mutex;
use zbus::zvariant::OwnedValue;

struct Server(Arc<Mutex<Vec<String>>>);

#[test]
fn routine_logs_require_explicit_debug_setting() {
    for (setting, expected) in [
        (None, false),
        (Some("NO"), false),
        (Some("yes"), false),
        (Some("YES"), true),
    ] {
        let mut command = std::process::Command::new(std::env::current_exe().unwrap());
        command.args([
            "--exact",
            "maliit::tests::focus_requests_use_maliit_peer_protocol",
            "--nocapture",
        ]);
        if let Some(value) = setting {
            command.env("SLINT_KB_DEBUG", value);
        } else {
            command.env_remove("SLINT_KB_DEBUG");
        }
        let output = command.output().unwrap();
        assert!(output.status.success());
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert_eq!(
            stderr.contains("Maliit: activateContext succeeded"),
            expected
        );
        assert_eq!(stderr.contains("Maliit: requesting keyboard"), expected);
    }
}

#[test]
fn modified_empty_text_keys_keep_shortcuts_and_event_kind() {
    for (key, expected) in [(0x41, "a"), (0x43, "c"), (0x56, "v"), (0x58, "x")] {
        for kind in [6, 7] {
            let event = translate_key(kind, key, 0x06000000, String::new(), true, 0).unwrap();
            assert_eq!(event.key_event.text.as_str(), expected);
            assert!(event.key_event.modifiers.control);
            assert!(event.key_event.modifiers.shift);
            assert!(event.key_event.repeat);
            assert_eq!(
                event.event_type,
                if kind == 6 {
                    KeyEventType::KeyPressed
                } else {
                    KeyEventType::KeyReleased
                }
            );
        }
    }
    assert!(translate_key(6, 0x56, 0x04000000, String::new(), false, 1).is_none());
    assert!(translate_key(6, 0x56, 0, String::new(), false, 0).is_none());
    assert!(translate_key(6, 0x01000020, 0x04000000, String::new(), false, 0).is_none());
    assert!(translate_key(8, 0x56, 0x04000000, String::new(), false, 0).is_none());
    let ordinary = translate_key(6, 0x41, 0, "ä".into(), false, 0).unwrap();
    assert_eq!(ordinary.key_event.text.as_str(), "ä");
}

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
    fn update(&self, state: HashMap<String, OwnedValue>, changed: bool) {
        assert!(changed);
        assert_eq!(state.len(), 8);
        let focus = bool::try_from(state.get("focusState").unwrap()).unwrap();
        let secret = bool::try_from(state.get("hiddenText").unwrap()).unwrap();
        let prediction = bool::try_from(state.get("predictionEnabled").unwrap()).unwrap();
        assert!(!bool::try_from(state.get("correctionEnabled").unwrap()).unwrap());
        assert!(!bool::try_from(state.get("autocapitalizationEnabled").unwrap()).unwrap());
        assert!(!bool::try_from(state.get("visualizationPriority").unwrap()).unwrap());
        assert_eq!(i32::try_from(state.get("contentType").unwrap()).unwrap(), 0);
        assert_eq!(
            i32::try_from(state.get("inputMethodMode").unwrap()).unwrap(),
            0
        );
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
    // A socket pair exercises the peer wire contract without a running Maliit
    // service; the weak window means callbacks are not tested as UI input here.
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
                active_generation: Arc::new(AtomicU64::new(0)),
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
