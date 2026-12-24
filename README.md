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

The Slint theme and Material Symbols icons are adapted from
[Cheip OS](https://github.com/cheipstudio-cmyk/cheip-os); the icon license is
in `ui/ICONS-LICENSE.txt`. JetBrains Mono is distributed under the license in
`fonts/OFL.txt`.

## How to test

```
$ systemd-run --user --scope --quiet env SLINT_SCALE_FACTOR=2 CODE_UT_MALIIT_DBUS=1 WINIT_UNIX_BACKEND=wayland /tmp/codeut
```
