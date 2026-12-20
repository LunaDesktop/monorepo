# Luna Calculator (`luna-calculator`)

Standard and scientific calculator for the Luna environment, built on libLuna.
All arithmetic is performed locally in the app — no GTK, no database, and no network.

![Standard mode](../../docs/images/calculator-standard.png)

![Calculation history](../../docs/images/calculator-history.png)

![Scientific mode](../../docs/images/calculator-scientific.png)

![Application menu](../../docs/images/calculator-menu.png)

![Settings](../../docs/images/calculator-settings.png)

![About the calculator](../../docs/images/calculator-about.png)

## Features

- **Standard** — the four basic operations, percentages, sign change, parentheses and memory
  of the last result (`Ans`).
- **Scientific** — trigonometry (`sin`, `cos`, `tan` and inverse functions),
  logarithms (`ln`, `log`), roots, powers, factorial, reciprocal, `π`, `e`,
  scientific notation (`EXP`, `10ˣ`) and a `DEG`/`RAD` toggle.
- **Live preview** — the result appears below the expression even before `=`.
- **Keyboard** — digits, operators, `Enter` (=), `Backspace`, `Esc` (clear),
  `Ctrl+C` (copy result), `Ctrl+V` (paste expression), `Ctrl+H` (history),
  `Ctrl+,` (settings), `F1` (about).
- **Menu** — hamburger in the title bar with **History**, **Settings**
  and **About Calculator**.
- **History** — the last 100 calculations; clicking inserts the result, with a
  **Clear history** button; saved in `~/.local/share/luna/calculator/history.tsv`.
- **Settings** — angle unit (`DEG`/`RAD`) and startup mode
  (`Standard`/`Scientific`), saved in `~/.config/luna/calculator.conf`.
  The startup mode takes effect on the next launch; the current mode is changed
  by the toggle in the title bar.
- **Responsiveness** — standard mode starts in a narrower window, scientific in a wider one;
  in a narrow window the scientific panel is laid out above the standard one. A long expression
  is scaled to fit, then truncated with an ellipsis on the left.
- **Implicit multiplication** — `2π`, `3(4+5)` and `2sin(30)` work without an extra `×`.
- **Percent and modulo** — `%` is postfix (`50%` = `0.5`), and `mod` computes the remainder
  of division (`7 mod 3` = `1`).

## Running

```sh
cargo run --manifest-path apps/luna-calculator/Cargo.toml
cargo run --manifest-path apps/luna-calculator/Cargo.toml -- --scientific
cargo test --manifest-path apps/luna-calculator/Cargo.toml --lib
cargo run --manifest-path apps/luna-calculator/Cargo.toml --bin preview
```

## Shortcuts

| Key | Action |
|---|---|
| `0`–`9`, `.` | enter a number |
| `+`, `-`, `*`, `/`, `^`, `%`, `!` | operators |
| `(` `)` | parentheses |
| `Enter` | calculate (`=`) |
| `Backspace` | delete the last character or the entire function (`sin(`) |
| `Esc`, `Delete` | clear the expression |
| `Ctrl+C` | copy the result |
| `Ctrl+V` | paste an expression |
| `Ctrl+H` | open history |
| `Ctrl+,` | open settings |
| `F1` | about |

## Privacy

The app does not know the user account and makes no network requests.
Locally it stores the calculation history (`history.tsv`, permissions `0600`) as well as the angle
unit and startup mode in `~/.config/luna/calculator.conf`. The history can be
cleared from the panel; the rest of the state lives in the process's memory.

## License

GNU GPL v3.0 or later (`GPL-3.0-or-later`) — full text in [`LICENSE`](LICENSE).
© 2026 Luna Project.
