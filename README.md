# code-ut
Fork of [cheip-os code editor](https://github.com/cheipstudio-cmyk/cheip-os/tree/main/apps/code)

## Building

The ARM64 GitHub Actions workflow builds and tests on Ubuntu 24.04 and
uploads `code-ut-ubuntu-24.04-arm64` as a workflow artifact. Download and
extract its tarball to get the executable and licenses. The workflow can also
be started manually from the Actions tab. This is not an Ubuntu Touch Click
package.

For a local build, install Rust, pkg-config, fontconfig, Wayland and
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
keyboard. The editor and terminal accept committed input-method text as well
as physical keys. This experimental integration depends on the compositor
supporting the Wayland text-input-v3 protocol used by Slint/winit; it has not
yet been verified with Ubuntu Touch's Maliit keyboard. The custom editor does
not display preedit text or support input-method surrounding-text edits.

The Slint theme and Material Symbols icons are adapted from
[Cheip OS](https://github.com/cheipstudio-cmyk/cheip-os); the icon license is
in `ui/ICONS-LICENSE.txt`. JetBrains Mono is distributed under the license in
`fonts/OFL.txt`.
