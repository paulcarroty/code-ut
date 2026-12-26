use std::time::Duration;
use zbus::blocking::{connection::Builder, Connection, Proxy};

const SERVICE: &str = "com.lomiri.content.dbus.Service";
const MIME: &str = "text/plain";
const MAX_BYTES: usize = 4 * 1024 * 1024;
const MAX_FORMATS: usize = 16;

fn encode(text: &str) -> Result<Vec<u8>, &'static str> {
    let size = 20usize
        .checked_add(MIME.len())
        .and_then(|n| n.checked_add(text.len()))
        .filter(|n| *n <= MAX_BYTES)
        .ok_or("text exceeds the Content Hub size limit")?;
    let mut result = Vec::with_capacity(size);
    for value in [
        1,
        20,
        MIME.len() as i32,
        (20 + MIME.len()) as i32,
        text.len() as i32,
    ] {
        result.extend_from_slice(&value.to_ne_bytes());
    }
    result.extend_from_slice(MIME.as_bytes());
    result.extend_from_slice(text.as_bytes());
    Ok(result)
}

fn decode(bytes: &[u8]) -> Result<String, &'static str> {
    if bytes.len() > MAX_BYTES {
        return Err("pasteboard data exceeds the size limit");
    }
    let number = |at: usize| -> Option<usize> {
        let value = i32::from_ne_bytes(bytes.get(at..at.checked_add(4)?)?.try_into().ok()?);
        usize::try_from(value).ok()
    };
    let count = number(0)
        .filter(|n| *n <= MAX_FORMATS)
        .ok_or("invalid pasteboard header")?;
    let header_end = 4 + count * 16;
    if bytes.len() < header_end {
        return Err("truncated pasteboard header");
    }
    let mut text = None;
    for i in 0..count {
        let base = 4 + i * 16;
        let offset = number(base).ok_or("invalid MIME offset")?;
        let length = number(base + 4).ok_or("invalid MIME length")?;
        let data_offset = number(base + 8).ok_or("invalid data offset")?;
        let data_length = number(base + 12).ok_or("invalid data length")?;
        let slice = |start: usize, len: usize| {
            if start < header_end {
                return None;
            }
            bytes.get(start..start.checked_add(len)?)
        };
        let mime = slice(offset, length).ok_or("invalid MIME range")?;
        let data = slice(data_offset, data_length).ok_or("invalid data range")?;
        if mime.eq_ignore_ascii_case(b"text/plain;charset=utf-8") {
            return String::from_utf8(data.to_vec()).map_err(|_| "pasteboard text is not UTF-8");
        }
        if mime.eq_ignore_ascii_case(MIME.as_bytes()) {
            text = Some(data);
        }
    }
    String::from_utf8(text.ok_or("pasteboard contains no plain text")?.to_vec())
        .map_err(|_| "pasteboard text is not UTF-8")
}

fn connection() -> zbus::Result<Connection> {
    let connection = Builder::session()?
        .method_timeout(Duration::from_secs(2))
        .build()?;
    Ok(connection)
}

pub fn copy(text: &str) -> Result<Option<()>, String> {
    let connection = connection().map_err(|e| e.to_string())?;
    let data = encode(text).map_err(str::to_owned)?;
    let proxy = Proxy::new(&connection, SERVICE, "/", SERVICE).map_err(|e| e.to_string())?;
    // The Lomiri Wayland clipboard bridge uses an empty surface id; authorization remains with the service.
    let accepted: bool = match proxy.call("CreatePaste", &("code-ut", "", data, vec![MIME])) {
        Ok(accepted) => accepted,
        Err(zbus::Error::MethodError(name, _, _))
            if name.as_str() == "org.freedesktop.DBus.Error.ServiceUnknown" =>
        {
            return Ok(None)
        }
        Err(error) => return Err(error.to_string()),
    };
    if !accepted {
        return Err("Content Hub rejected the copy request".into());
    }
    Ok(Some(()))
}

pub fn paste() -> Result<Option<String>, String> {
    let connection = connection().map_err(|e| e.to_string())?;
    let proxy = Proxy::new(&connection, SERVICE, "/", SERVICE).map_err(|e| e.to_string())?;
    let bytes: Vec<u8> = match proxy.call("GetLatestPasteData", &("",)) {
        Ok(bytes) => bytes,
        Err(zbus::Error::MethodError(name, _, _))
            if name.as_str() == "org.freedesktop.DBus.Error.ServiceUnknown" =>
        {
            return Ok(None)
        }
        Err(error) => return Err(error.to_string()),
    };
    decode(&bytes).map(Some).map_err(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};

    #[test]
    fn text_round_trip_and_bad_data() {
        for text in ["", "hello 🌍\nλ"] {
            assert_eq!(decode(&encode(text).unwrap()).unwrap(), text);
        }
        for data in [&[][..], &[1, 0, 0, 0][..], &[255; 20][..]] {
            assert!(decode(data).is_err());
        }
        let mut bad = encode("hello").unwrap();
        bad[12..16].copy_from_slice(&i32::MAX.to_ne_bytes());
        assert!(decode(&bad).is_err());
        assert!(encode(&"a".repeat(MAX_BYTES)).is_err());
    }

    struct MockHub(Arc<Mutex<Vec<u8>>>, Arc<AtomicBool>);

    #[zbus::interface(name = "com.lomiri.content.dbus.Service")]
    impl MockHub {
        #[zbus(name = "CreatePaste")]
        fn create_paste(
            &self,
            _app: &str,
            surface: &str,
            data: Vec<u8>,
            types: Vec<String>,
        ) -> bool {
            assert!(surface.is_empty());
            assert_eq!(types, [MIME]);
            if !self.1.load(Ordering::Relaxed) {
                return false;
            }
            *self.0.lock().unwrap() = data;
            true
        }

        #[zbus(name = "GetLatestPasteData")]
        fn latest(&self, surface: &str) -> Vec<u8> {
            assert!(surface.is_empty());
            self.0.lock().unwrap().clone()
        }
    }

    #[test]
    #[ignore = "requires an isolated session bus"]
    fn content_hub_dbus_round_trip() {
        assert_eq!(paste().unwrap(), None);
        assert_eq!(copy("not sent").unwrap(), None);
        let data = Arc::new(Mutex::new(Vec::new()));
        let accepts = Arc::new(AtomicBool::new(true));
        let _server = Builder::session()
            .unwrap()
            .name(SERVICE)
            .unwrap()
            .serve_at("/", MockHub(data.clone(), accepts.clone()))
            .unwrap()
            .build()
            .unwrap();
        *data.lock().unwrap() = encode("from other app").unwrap();
        assert_eq!(paste().unwrap().as_deref(), Some("from other app"));
        assert_eq!(copy("from editor").unwrap(), Some(()));
        assert_eq!(decode(&data.lock().unwrap()).unwrap(), "from editor");
        accepts.store(false, Ordering::Relaxed);
        assert!(copy("must not delete").is_err());
        assert_eq!(decode(&data.lock().unwrap()).unwrap(), "from editor");
    }
}
