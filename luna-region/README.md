# luna-region

Luna's region and calendar helpers: shared date formatting, month names and weekday
names used by the clock, calendar and panel.

Kept separate from `luna-i18n` so the translation runtime has no dependency on
`libluna-core` types.

## Building and testing

```sh
cargo build --locked
cargo test --locked
```

## License

**Mozilla Public License 2.0** (`MPL-2.0`) — full text in [`LICENSE`](LICENSE).
