# luna-eq

Ten-band graphic equalizer for Luna — a standalone **LADSPA** plugin loaded by PipeWire's
`libpipewire-module-filter-chain`.

The plugin is self-contained: it does not depend on libLuna or any external libraries.
Each band is a one-octave peaking biquad filter (31 Hz … 16 kHz, Q ≈ 1.414, ±12 dB),
plus a preamplifier. Bands set to 0 dB are bypassed.

The plugin is per-channel; PipeWire's filter chain creates one instance per audio
channel, so the DSP code does not need to know the channel count.

## Building

```sh
cargo build --release --locked
```

The resulting library is `target/release/libluna_eq.so`.

## License

GNU GPL v3.0 or later (`GPL-3.0-or-later`) — full text in [`LICENSE`](LICENSE).
© 2026 Luna Project.
