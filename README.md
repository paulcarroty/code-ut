# code-ut
Fork of [cheip-os code editor](https://github.com/cheipstudio-cmyk/cheip-os/tree/main/apps/code)

## Building

The ARM64 GitHub Actions workflow builds on Ubuntu 24.04 and
uploads `code-ut-ubuntu-24.04-arm64` directly as a workflow artifact. The
workflow can also be started manually from the Actions tab. This is not an
Ubuntu Touch Click package.

For a local build, install Rust, pkg-config, D-Bus, fontconfig, Wayland and
xkbcommon development packages, then run `cargo run --locked`.

This is an experimental standalone port: it uses a Wayland window, an XDG
desktop portal for folder selection and the system clipboard. These integrations
and on-screen keyboard support still need testing on Ubuntu Touch 24.04.
The clipboard requires a compositor with Wayland data-control support, or
XWayland; folder selection requires an XDG portal and file chooser.
The original Cheip share sheet is not available; export saves a copy to
`~/Downloads`. This build does not provide Click packaging or confinement.

### On-screen keyboard

Tap an open document or the terminal to focus it and request the system
keyboard. On systems with Wayland text-input-v3, Slint handles the input
method. Ubuntu Touch devices that do not advertise that protocol can try the
experimental Maliit D-Bus bridge:

```sh
CODE_UT_MALIIT_DBUS=1 WINIT_UNIX_BACKEND=wayland ./code-ut
```

The bridge uses the Rust `maliit` crate for ordinary text and the existing
direct D-Bus client for password fields, because the crate cannot mark a field
as hidden. It requires the session's running Maliit service and must not be
enabled alongside another input-method bridge. The crate integration has not
yet been verified on Ubuntu Touch. Predictive input is disabled. The crate
does not expose preedit or replacement offsets, so replacement commits may be
inserted at the cursor rather than replacing the intended text.

The Slint theme and Material Symbols icons are adapted from
[Cheip OS](https://github.com/cheipstudio-cmyk/cheip-os); the icon license is
in `ui/ICONS-LICENSE.txt`. JetBrains Mono is distributed under the license in
`fonts/OFL.txt`.
