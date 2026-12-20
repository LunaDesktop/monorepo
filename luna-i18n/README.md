# luna-i18n

Luna's multilingual runtime — no gettext and no external dependencies.

The translation engine itself lives in `libluna-i18n` and is **instance-based**: it owns no
global state. This crate adds Luna desktop policy on top of it:

- `LunaI18n` — the application-owned translation runtime,
- common interface catalogs bundled with the crate,
- reading and writing `$XDG_CONFIG_HOME/luna/locale.conf`,
- session environment propagation,
- runtime catalog discovery in `/usr/share/luna/i18n` and user data directories,
- an opt-in `legacy-global` compatibility shim (disabled by default).

Package-specific strings live in each package's own `i18n/<lang>.lang` catalog and are
composed with [`LunaI18n::from_config_with`].

## Example

```rust
use luna_i18n::LunaI18n;

let runtime = LunaI18n::from_config();
assert_eq!(runtime.tr("Appearance"), "Wygląd");
```

Or with package catalogs:

```rust
let runtime = LunaI18n::from_config_with(&[
    ("en", include_str!("../i18n/en.lang")),
    ("pl", include_str!("../i18n/pl.lang")),
    ("de", include_str!("../i18n/de.lang")),
]);
```

## Building and testing

```sh
cargo build --locked
cargo test --locked
```

## License

**Mozilla Public License 2.0** (`MPL-2.0`) — full text in [`LICENSE`](LICENSE).
