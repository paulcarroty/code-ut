#!/usr/bin/env bash
set -eu

usage() {
    cat <<'EOF'
Usage: bash diagnose-maliit.sh [--mode gtk|code] [--seconds 3..120]

Requests the keyboard through Maliit's peer D-Bus protocol, waits, then hides it.
Run as the logged-in phone user in the graphical session; close Code UT first.
The GTK mode sends the GTK example's widget properties. The code mode sends
Code UT's current properties. No GTK application is needed.

Watch the screen: a successful D-Bus call does not prove the keyboard appeared.
If it appears, tap a key. The probe reports callbacks but never prints the text.
Use non-sensitive test input; the keyboard itself may retain prediction data.
EOF
}

mode=gtk
seconds=20
while [ "$#" -gt 0 ]; do
    case "$1" in
        --mode)
            [ "$#" -ge 2 ] || { usage >&2; exit 2; }
            mode=$2
            shift 2
            ;;
        --seconds)
            [ "$#" -ge 2 ] || { usage >&2; exit 2; }
            seconds=$2
            shift 2
            ;;
        -h|--help)
            usage
            exit 0
            ;;
        *)
            echo "Unknown argument: $1" >&2
            usage >&2
            exit 2
            ;;
    esac
done

case "$mode" in gtk|code) ;; *) echo "Invalid mode: $mode" >&2; exit 2 ;; esac
case "$seconds" in ''|*[!0-9]*) echo "Seconds must be an integer" >&2; exit 2 ;; esac
if [ "${#seconds}" -gt 3 ] || [ "$seconds" -lt 3 ] || [ "$seconds" -gt 120 ]; then
    echo "Seconds must be between 3 and 120" >&2
    exit 2
fi

if ! command -v /usr/bin/python3 >/dev/null 2>&1; then
    echo "Missing /usr/bin/python3" >&2
    exit 1
fi

exec /usr/bin/python3 - "$mode" "$seconds" <<'PY'
import os
import signal
import sys

try:
    from gi.repository import Gio, GLib
except ImportError as error:
    print(f"Missing Python GIO bindings: {error}", file=sys.stderr)
    print("The probe requires the system python3-gi package.", file=sys.stderr)
    sys.exit(1)

mode, duration = sys.argv[1], int(sys.argv[2])
server_path = "/com/meego/inputmethod/uiserver1"
server_iface = "com.meego.inputmethod.uiserver1"
context_path = "/com/meego/inputmethod/inputcontext"
context_iface = "com.meego.inputmethod.inputcontext1"
# Probe-only introspection schema: it includes two callbacks not implemented
# by the Rust bridge. It reports calls but does not deliver input to a widget.
iface_xml = """
<node><interface name="com.meego.inputmethod.inputcontext1">
  <method name="activationLostEvent"/>
  <method name="imInitiatedHide"/>
  <method name="commitString"><arg type="s"/><arg type="i"/><arg type="i"/><arg type="i"/></method>
  <method name="updatePreedit"><arg type="s"/><arg type="a(iii)"/><arg type="i"/><arg type="i"/><arg type="i"/></method>
  <method name="keyEvent"><arg type="i"/><arg type="i"/><arg type="i"/><arg type="s"/><arg type="b"/><arg type="i"/><arg type="y"/></method>
  <method name="updateInputMethodArea"><arg type="i"/><arg type="i"/><arg type="i"/><arg type="i"/></method>
  <method name="setGlobalCorrectionEnabled"><arg type="b"/></method>
  <method name="setRedirectKeys"><arg type="b"/></method>
  <method name="setDetectableAutoRepeat"><arg type="b"/></method>
  <method name="setSelection"><arg type="i"/><arg type="i"/></method>
  <method name="setLanguage"><arg type="s"/></method>
  <method name="preeditRectangle"><arg type="b" direction="out"/><arg type="i" direction="out"/><arg type="i" direction="out"/><arg type="i" direction="out"/><arg type="i" direction="out"/></method>
  <method name="selection"><arg type="b" direction="out"/><arg type="s" direction="out"/></method>
  <method name="notifyExtendedAttributeChanged"><arg type="i"/><arg type="s"/><arg type="s"/><arg type="s"/><arg type="v"/></method>
  <method name="pluginSettingsLoaded"><arg type="a(sssia(ssibva{sv}))"/></method>
</interface></node>
"""

loop = GLib.MainLoop()
failed = False
stopping = False
shown = False
peer = None
registration = 0
callbacks = 0


def report(message):
    print(message, flush=True)


def on_context_call(connection, sender, path, interface, method, parameters, invocation):
    global callbacks
    callbacks += 1
    if method == "updateInputMethodArea":
        _, _, width, height = parameters.unpack()
        report(f"CALLBACK {method}: {width}x{height}")
    else:
        report(f"CALLBACK {method}" + (" (contents omitted)" if method in ("commitString", "updatePreedit", "keyEvent") else ""))
    if method == "preeditRectangle":
        invocation.return_value(GLib.Variant("(biiii)", (False, 0, 0, 0, 0)))
    elif method == "selection":
        invocation.return_value(GLib.Variant("(bs)", (False, "")))
    else:
        invocation.return_value(GLib.Variant("()", ()))


def widget_state(focused):
    # Compare GTK-style prediction settings with the Rust bridge's settings.
    prediction = mode == "gtk"
    return GLib.Variant("(a{sv}b)", ({
        "focusState": GLib.Variant("b", focused),
        "contentType": GLib.Variant("i", 0),
        "correctionEnabled": GLib.Variant("b", prediction),
        "predictionEnabled": GLib.Variant("b", prediction),
        "autocapitalizationEnabled": GLib.Variant("b", prediction),
        "hiddenText": GLib.Variant("b", False),
        "inputMethodMode": GLib.Variant("i", 0),
        "visualizationPriority": GLib.Variant("b", False),
    }, True))


def call(method, params, after):
    report(f"CALL {method}")

    def finished(connection, result):
        global failed
        try:
            connection.call_finish(result)
            report(f"OK   {method}")
        except GLib.Error as error:
            report(f"FAIL {method}: {error.message}")
            failed = True
            if stopping:
                loop.quit()
            else:
                stop()
            return
        after()

    peer.call(None, server_path, server_iface, method, params, None,
              Gio.DBusCallFlags.NO_AUTO_START, 5000, None, finished)


def stop():
    global stopping
    if stopping:
        return False
    stopping = True
    if peer is None or peer.is_closed():
        loop.quit()
    else:
        call("updateWidgetInformation", widget_state(False),
             lambda: call("hideInputMethod", None, loop.quit))
    return False


def begin_wait():
    global shown
    shown = True
    report(f"Observe the screen now; waiting {duration} seconds.")
    report("If the keyboard appears, tap a non-sensitive test key.")
    GLib.timeout_add_seconds(duration, stop)


def on_closed(connection, remote_peer_vanished, error):
    global failed
    if not stopping:
        failed = True
        report(f"FAIL peer connection closed: {error.message if error else 'no detail'}")
        loop.quit()


report(f"Mode: {mode}; duration: {duration}s")
report("The probe will not print typed or clipboard text.")
if not os.environ.get("DBUS_SESSION_BUS_ADDRESS"):
    report("DBUS_SESSION_BUS_ADDRESS is not set; a session bus may be unavailable.")

try:
    # Discover on the session bus, then export the context on the peer bus.
    session = Gio.bus_get_sync(Gio.BusType.SESSION, None)
    report("OK   session D-Bus")
    reply = session.call_sync(
        "org.maliit.server", "/org/maliit/server/address",
        "org.freedesktop.DBus.Properties", "Get",
        GLib.Variant("(ss)", ("org.maliit.Server.Address", "address")),
        GLib.VariantType.new("(v)"), Gio.DBusCallFlags.NONE, 5000, None)
    address = reply.unpack()[0]
    if not isinstance(address, str) or not address:
        raise ValueError("Maliit returned an empty or invalid address")
    report("OK   Maliit peer address obtained")
    peer = Gio.DBusConnection.new_for_address_sync(
        address, Gio.DBusConnectionFlags.AUTHENTICATION_CLIENT, None, None)
    peer.connect("closed", on_closed)
    report("OK   peer connection")
    node = Gio.DBusNodeInfo.new_for_xml(iface_xml)
    registration = peer.register_object(context_path, node.interfaces[0], on_context_call, None, None)
    if not registration:
        raise RuntimeError("could not register input context")
    report("OK   input context exported")
    GLib.unix_signal_add(GLib.PRIORITY_DEFAULT, signal.SIGINT, stop)
    GLib.unix_signal_add(GLib.PRIORITY_DEFAULT, signal.SIGTERM, stop)
    call("activateContext", None,
         lambda: call("updateWidgetInformation", widget_state(True),
                      lambda: call("showInputMethod", None, begin_wait)))
    loop.run()
except (GLib.Error, ValueError, RuntimeError) as error:
    report(f"FAIL setup: {error}")
    failed = True
finally:
    if peer and not peer.is_closed():
        if registration:
            peer.unregister_object(registration)
        try:
            peer.close_sync(None)
        except GLib.Error as error:
            report(f"FAIL closing connection: {error.message}")
            failed = True

report(f"Finished. Callbacks received: {callbacks}.")
if shown:
    report("Report whether the keyboard actually appeared; OK calls alone are not proof.")
sys.exit(1 if failed else 0)
PY
