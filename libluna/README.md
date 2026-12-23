# libLuna

libLuna is a lightweight, pure-Rust GUI toolkit for the **Luna** desktop — a from-scratch alternative to **GTK4 + libadwaita**.

![Luna Settings — light](../docs/images/settings-light.png)

## Crates

| Crate | Responsibility |
| --- | --- |
| `libluna` | Facade: one import for core, render, platform and widgets, plus `prelude` |
| `libluna-core` | Geometry, colors, scale, events, theme tokens and system primitives |
| `libluna-render` | Scene graph and CPU/GPU rendering, text rasterization and images |
| `libluna-platform` | Wayland integration: xdg-shell, wlr-layer-shell, input and the event loop |
| `libluna-widgets` | Widgets: buttons, entries, header bars, tabs, lists, sheets, cards, and more |
| `libluna-services` | System services outside the UI facade: accounts, OS, printers, trusted apps |
| `libluna-i18n` | Instance-based translation engine without global state |
| `luna-text` | Text shaping with harfrust, bidi and line breaking |

## Why there is no `libluna.so`?

libLuna is a **separate project/repository and Cargo workspace** (published as
[`LunaDesktop/libLuna`](https://github.com/LunaDesktop/libLuna)), but it is a Rust
library, not an executable. Rust has no stable ABI, so crates are linked **statically**
into each application binary at build time (`libluna` is a normal Cargo dependency, not
a runtime shared library). This is the same model used by the applications in the Luna
meta-repository; the standalone repositories rewrite path dependencies to this Git
repository (see `.publish/sync_standalone.py`).

The system package `libluna` therefore ships the toolkit's runtime data in
`share/luna` (translations, themes, license) rather than a `.so`. A dynamically linked
`libluna.so` would require a new stable C ABI (`cdylib` + headers + FFI wrappers for all
applications), which is a separate architectural project — not a packaging change.

## Building

```sh
cargo build --release --locked
cargo test --locked
```

## Using it in an application

```toml
[dependencies]
libluna = { path = "../libluna/crates/libluna" }
# libluna = { git = "https://github.com/LunaDesktop/libLuna.git" }
```

```rust
use libluna::prelude::*;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let config = AppConfig::new("My app").initial_size(800, 600);
    run(config, |frame: &mut Frame| {
        // frame.events, frame.scene, frame.theme, frame.text
    })
}
```

A working minimal example lives in `crates/libluna/examples/minimal.rs`; the widget
gallery is in `crates/libluna/examples/widgets.rs`.

## Scaffolder

```sh
./tools/libluna-new.sh ~/projects/my-app
cd ~/projects/my-app && cargo run
```

## Screenshots

![Widgets](../docs/images/widgets.png)

![Gallery](../docs/images/gallery.png)

![Styles](../docs/images/styles.png)

![Layout from the layout tree](../docs/images/layout.png)

## License

**libLuna** is licensed under the **Mozilla Public License 2.0** (`MPL-2.0`).
The full text is in [`LICENSE`](LICENSE).
