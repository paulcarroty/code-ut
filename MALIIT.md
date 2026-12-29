# Maliit integration

This experimental bridge is an alternative to native Wayland text-input support
on Ubuntu Touch. It follows the
[Ubuntu Touch GTK Maliit module](https://github.com/TheSittingPenguin96/ut-gtk3-app-template/tree/main/src/gtk-im-maliit);
it is not a general implementation of every Maliit feature. Do not enable it
alongside another input-method bridge. See the README for launch and diagnostic
instructions.

## Wayland protocol availability

Wayland support is not all-or-nothing. The compositor must advertise the
particular global an application or keyboard uses, and support varies with the
Ubuntu Touch image, compositor version and session. In particular, do not
assume that behavior of current upstream Mir applies to Lomiri's Mir.

| Interface | Role and relevance |
| --- | --- |
| `wl_seat` / `wl_keyboard` | Core physical keyboard input to the focused surface. Their availability does **not** imply that an on-screen keyboard can compose text into an app. |
| `zwp_text_input_manager_v3` (`text-input-unstable-v3`) | Client-side input-method focus, preedit and committed text. This is the native Wayland path relevant to Slint/winit. The Ubuntu Touch setup described by the [GTK Maliit module](https://github.com/TheSittingPenguin96/gtk-im-maliit) advertises no text-input protocol, so this path cannot raise or receive text from Maliit there. Other text-input versions are distinct interfaces, not interchangeable with v3. |
| `zwp_input_method_manager_v2` and `zwp_virtual_keyboard_manager_v1` | Compositor-facing input-method and virtual-keyboard extensions used by some other on-screen keyboards; see [Mir's OSK discussion](https://github.com/canonical/mir/issues/2063). They are not the client-side text-input protocol and are not required by this direct Maliit D-Bus bridge. Check the actual compositor before assuming either is available. |
| `wl_data_device_manager` / `wl_data_device` | Core clipboard selection and drag-and-drop. Do not equate missing text-input with a missing clipboard: the [Ubuntu Touch Mir source branch](https://github.com/ubports/mir/tree/577efb368c547a7f3fb56d71b7845c8b835d997f/src/server/frontend_wayland) includes a data-device implementation. Clipboard access still depends on focus, selection offers, input serials and integration with the desktop's clipboard. |
| `zwlr_data_control_manager_v1` / `ext_data_control_manager_v1` | Optional data-control extensions supported by the app's `arboard` Wayland fallback. Neither is a core Wayland interface or implemented in the linked older Ubuntu Touch Mir frontend. Check their availability on the actual image; if Wayland data-control initialization fails, arboard tries X11/XWayland instead. |
| `zwp_primary_selection_device_manager_v1` | Optional primary selection (typically select-to-copy/middle-click), separate from the normal clipboard. It is not implemented in the linked older Mir frontend; its presence on other images should be checked independently. It is not needed for this app's normal copy/paste path. |

The bridge bypasses the missing text-input path by talking directly to Maliit
over peer D-Bus; a key press, committed text, and a clipboard transfer remain
separate operations. For editor copy and paste, `src/main.rs` first uses
Lomiri Content Hub's D-Bus pasteboard (`src/content_clipboard.rs`). If the
service is absent, it falls back to Slint's Wayland clipboard
(`smithay-clipboard`, using the core data-device path); copy may then try
arboard's data-control or X11 backend. Paste does not use arboard. A Content
Hub error is reported rather than silently falling back. This is a practical
integration choice, not proof that core Wayland clipboard is universally
unavailable. On-device clipboard interoperability still needs verification.
Maliit shortcut events such as Ctrl+V must also be routed by the GUI to the
appropriate paste handler; showing the keyboard alone does not provide paste.

On the device, run `wayland-info` in the same graphical session (install the
distribution's `wayland-utils` package if available) and look for the manager
and seat `interface` names above. An absent global means that protocol cannot
be bound in that session; an advertised global alone does not prove end-to-end
keyboard or clipboard operation. Check both versions and actual copy/paste
between apps, and use non-sensitive test data. The older source branch linked
above is evidence for that branch, not a guarantee about every Lomiri release.

## Architecture and lifecycle

```mermaid
sequenceDiagram
    participant UI as GUI / UI thread
    participant W as D-Bus bridge / worker
    participant Bus as Session bus
    participant M as Maliit peer
    UI->>W: focus(focused, secret, generation)
    W->>Bus: Get org.maliit.Server.Address.address
    Bus-->>W: peer address
    W->>M: connect and export input context
    W->>M: activateContext()
    W->>M: updateWidgetInformation(state, true)
    W->>M: showInputMethod()
    M->>W: commitString / updatePreedit / keyEvent
    W->>UI: queue event on UI thread
    UI->>W: focus(false, secret, generation)
    W->>M: updateWidgetInformation(state, true)
    W->>M: hideInputMethod()
```

The address is obtained from service `org.maliit.server`, object
`/org/maliit/server/address`, interface `org.maliit.Server.Address`, property
`address` (string). The connection to that address is **peer-to-peer**, not
another session-bus service: calls have no destination name. The client
exports `/com/meego/inputmethod/inputcontext` on that connection. The first
focus connects lazily; later focus changes reuse the peer. Failed focus calls
discard it, so a later focus can reconnect. The worker hides the keyboard when
its focus channel closes. These calls are blocking and run off the UI thread.
Incoming callbacks are handled by zbus and scheduled onto the UI thread.

Focus updates carry a monotonically increasing generation: odd means focused,
even means unfocused. The worker skips superseded updates, and callbacks check
the active generation both before queuing and on the UI thread. This prevents
queued input from being delivered after focus changes. This is not a per-widget
identity supplied by Maliit; the bridge cannot identify the original target of
a callback that arrives only after a new focus has become active.

## Wire schema used by this bridge

Signatures below use D-Bus types: `s` string, `i` signed 32-bit integer, `y`
byte, `b` boolean, `v` variant, `a` array and parentheses for a struct. Argument
order is significant. Methods return no values unless an output is shown.

### Client calls to Maliit

Object `/com/meego/inputmethod/uiserver1`, interface
`com.meego.inputmethod.uiserver1`:

| Method | Input signature | Use |
| --- | --- | --- |
| `activateContext` | empty | Called before each focused update. |
| `updateWidgetInformation` | `a{sv}b` | Widget-state dictionary and `true` flag. |
| `showInputMethod` | empty | Called after focused state. |
| `hideInputMethod` | empty | Called after unfocused state. |

The state dictionary contains the following variant values on both focus and
blur. These are this application's values, not a complete Maliit schema.

| Key | Variant type | Value |
| --- | --- | --- |
| `focusState` | `b` | Current focus |
| `hiddenText` | `b` | Whether the field is secret |
| `contentType` | `i` | `0` |
| `inputMethodMode` | `i` | `0` |
| `correctionEnabled` | `b` | `false` |
| `predictionEnabled` | `b` | `false` |
| `autocapitalizationEnabled` | `b` | `false` |
| `visualizationPriority` | `b` | `false` |

### Maliit calls to the client

Object `/com/meego/inputmethod/inputcontext`, interface
`com.meego.inputmethod.inputcontext1`:

| Method | Input signature and ordered arguments | Output | Bridge behavior |
| --- | --- | --- | --- |
| `commitString` | `siii`: text, replacement start, replacement length, cursor | empty | Commit text; reject nonzero replacement range; ignore cursor. |
| `updatePreedit` | `sa(iii)iii`: text, formats, replacement start, replacement length, cursor | empty | Send composition update; reject nonzero replacement range; ignore formats and cursor. |
| `keyEvent` | `iiisbiy`: type, key, modifiers, text, repeat, count, request | empty | Translate Qt key event; ignore count. |
| `activationLostEvent`, `imInitiatedHide` | empty | empty | Debug log only. |
| `updateInputMethodArea` | `iiii`: x, y, width, height | empty | Log dimensions only in debug mode. |
| `setLanguage` | `s` | empty | Ignored. |
| `setGlobalCorrectionEnabled`, `setRedirectKeys`, `setDetectableAutoRepeat` | `b` | empty | Ignored. |
| `setSelection` | `ii`: start, length | empty | Ignored. |
| `preeditRectangle` | empty | `biiii` | Returns false and a zero rectangle. |
| `selection` | empty | `bs` | Returns false and an empty string. |

`keyEvent` accepts Qt event type `6` (press) and `7` (release); request `1` and
other event types are dropped. Qt modifier bits are Shift `0x02000000`, Control
`0x04000000`, Alt `0x08000000`, and Meta `0x10000000`. The adapter maps Qt
Escape, Tab, Backspace, Return/Enter, Delete, Home, End and arrow key codes to
Slint's corresponding key text. For Ctrl+A through Ctrl+Z with empty text it
uses the lowercase letter, preserving shortcuts. Other keys use the supplied
text and are dropped if it is empty; see `translate_key` for the exact mapping.

## Adapting to another Rust GUI

1. Retain the discovery, peer connection, exported callback signatures and
   focus call ordering above. `src/maliit.rs` uses `zbus` with its `p2p`
   feature; `scripts/diagnose-maliit.sh` shows a separate GIO implementation.
2. Connect your framework's focus and secret-field notifications to the worker.
   Marshal incoming input to its UI thread and invalidate queued events on
   focus changes; do not call GUI objects from D-Bus threads.
3. Replace `dispatch.rs` and `InternalKeyEvent` with the framework's key,
   composition and commit APIs. Slint requires synthetic modifier key presses
   and releases around forwarded keys. That detail is Slint-specific.
4. Implement surrounding-text replacement, selection, cursor/preedit geometry,
   formatting and prediction only if your widgets can supply the needed state.
   This bridge rejects nonzero replacement ranges and does not provide selection
   or geometry. The custom editor and terminal do not display preedit text.

In Code UT, `ui/app.slint` reports focus through `CodeG.input-focus`;
`ui/keyboard-input.slint` provides a hidden focused `TextInput` for the custom
editor and terminal. It forwards key events and committed text to their
handlers. Regular `Field` widgets use their own `TextInput`. The bridge uses
Slint's internal event API, pinned to the Slint version in `Cargo.toml`.

`src/maliit/tests.rs` tests peer signatures and focus call order using a socket
pair, not a real keyboard. `tests/keyboard.rs` exercises Slint event delivery.
The diagnostic's XML includes two extra probe-only callbacks and reports
callbacks without inserting text. A successful D-Bus call does not establish
that a keyboard is visible or usable; check that on the target device.
