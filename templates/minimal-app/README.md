# Luna environment application template (libLuna)

Minimal start: one Wayland window, a light/dark theme and a ready `prelude`.

## Quick start (scaffolder)

From the libLuna root directory:

```bash
./tools/libluna-new.sh ~/projekty/moja-apka
cd ~/projekty/moja-apka
cargo run
```

The script will create the directory, generate `Cargo.toml` with the correct path to libLuna,
and copy `src/main.rs`.

## Manually

1. Copy this directory as the base for your application.
2. In `Cargo.toml`, replace `__LIBLUNA_PATH__` with the path to `crates/libluna`
   (or use a `git`/registry dependency):

   ```toml
   [dependencies]
   libluna = { path = "../libluna/crates/libluna" }
   # or:
   # libluna = { git = "https://github.com/LunaDesktop/libLuna.git" }
   ```
3. Replace `__APP_NAME__` with the package name.

## Structure

```rust
use libluna::prelude::*;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let config = AppConfig::new("My app").initial_size(800, 600);
    run(config, |frame: &mut Frame| {
        // frame.events  — input events
        // frame.scene   — scene graph to fill
        // frame.theme   — resolved theme (light/dark + accent)
        // frame.text    — text measurement (frame.measure_text)
    })
}
```
