# Luna Greeter

The Luna login screen — a **greetd** frontend built on libLuna. Authentication and
session startup are delegated to greetd/PAM; the greeter only draws the interface and
talks to the greetd IPC socket.

## Running

```sh
cargo build --release --locked --bins

# production (via greetd / luna-greeter-session)
luna-greeter

# preview inside an existing desktop session, without logging in
luna-greeter --preview

# list detected users and sessions
luna-greeter --list
```

Configuration and session integration are described in [`docs/greeter.md`](../docs/greeter.md).

## Screenshots

![Luna Greeter](../docs/images/greeter.png)

![Luna Greeter dark theme](../docs/images/greeter-dark.png)

![Session selection](../docs/images/greeter-sessions.png)

## License

GNU GPL v3.0 or later (`GPL-3.0-or-later`) — full text in [`LICENSE`](LICENSE).
© 2026 Luna Project.
