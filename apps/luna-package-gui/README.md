# luna-package-gui

Graphical front end for [luna-package](https://github.com/LunaDesktop/luna-package),
built on libLuna. It manages portable packages (`.deb`, `.rpm`, Arch packages,
AppImage, `.pag`, and `.exe`/`.msi` through Wine) in a private rootfs under
`~/.local/share/luna-package`.

## Building and running

```sh
cargo run --release
```

Open a package from the command line:

```sh
cargo run --release -- path/to/package.deb
```

## License

GNU GPL v3.0 or later (`GPL-3.0-or-later`) — full text in [`LICENSE`](LICENSE).
© 2026 Luna Project.
