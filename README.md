# code-ut
Fork of [cheip-os code editor](https://github.com/cheipstudio-cmyk/cheip-os/tree/main/apps/code)

## Building

The ARM64 GitHub Actions workflow builds on Ubuntu 24.04 and
uploads `code-ut-ubuntu-24.04-arm64` directly as a workflow artifact. The
workflow can also be started manually from the Actions tab. This is not an
Ubuntu Touch Click package.

For a local build, install Rust, pkg-config, fontconfig, Wayland and
xkbcommon development packages, then run `cargo run --locked`.

This is an experimental standalone port: it uses a Wayland window, an XDG
desktop portal for folder selection and the system clipboard. These integrations
and on-screen keyboard support still need testing on Ubuntu Touch 24.04.
Editor copy, cut and paste use Lomiri Content Hub when its service is running;
otherwise they use Slint's Wayland clipboard (with data-control or XWayland
as an editor copy fallback). Content Hub access still needs device testing.
Folder selection requires an XDG portal and file chooser.
The original Cheip share sheet is not available; export saves a copy to
`~/Downloads`. This build does not provide Click packaging or confinement.

### On-screen keyboard

Tap an open document or the terminal to focus it and request the system
keyboard. On systems with Wayland text-input-v3, Slint handles the input
method. Ubuntu Touch devices that do not advertise that protocol can try the
experimental Maliit D-Bus bridge:

```sh
systemd-run --user --scope --quiet env CODE_UT_MALIIT_DBUS=1 WINIT_UNIX_BACKEND=wayland ./code-ut
```

The bridge follows the focus and widget-state protocol of the
[Ubuntu Touch GTK Maliit module](https://github.com/TheSittingPenguin96/ut-gtk3-app-template/tree/main/src/gtk-im-maliit),
adapted for Slint. It requires the session's running Maliit service and must
not be enabled alongside another input-method bridge. The separate scope is
important when launching from Terminal so Lomiri can identify the focused app.
Keyboard display and typing have been confirmed on a device; clipboard
shortcuts still need device verification. Predictive input is disabled; the custom
editor and terminal do not support surrounding-text replacement or display
preedit text.

Some Ubuntu Touch/Lomiri setups do not advertise the text-input extension
needed by Slint for the on-screen keyboard. Clipboard
transfer is a separate issue: ordinary Wayland clipboard access depends on
focus and compositor integration, and the optional data-control extension is
not universally available. See [Wayland protocol availability](MALIIT.md#wayland-protocol-availability)
for the interfaces, limitations, and ways to inspect a device.

Tap to place the cursor; press and hold a word to select it. Tap another
position to extend the selection.

Routine Maliit diagnostic logs are disabled by default. To enable them, add
`SLINT_KB_DEBUG=YES` to the launch environment. Errors remain visible.

Slint uses the upstream `smithay-clipboard` for its Wayland clipboard.

For an independent protocol probe, close Code UT and run
`bash scripts/diagnose-maliit.sh --mode gtk`. Observe whether the keyboard
appears; successful D-Bus calls do not prove it is visible. The `code` mode
uses the app's current widget properties. The probe needs system Python GIO
bindings and does not print typed or clipboard text.

For the D-Bus schema, message flow, and guidance for adapting the bridge to
other Rust GUI frameworks, see [Maliit integration](MALIIT.md).

The Slint theme and Material Symbols icons are adapted from
[Cheip OS](https://github.com/cheipstudio-cmyk/cheip-os); the icon license is
in `ui/ICONS-LICENSE.txt`. JetBrains Mono is distributed under the license in
`fonts/OFL.txt`.

## How to test

```
$ systemd-run --user --scope --quiet env SLINT_SCALE_FACTOR=2 CODE_UT_MALIIT_DBUS=1 WINIT_UNIX_BACKEND=wayland /tmp/codeut
```
