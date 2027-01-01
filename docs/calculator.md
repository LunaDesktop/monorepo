# Luna Calculator — standard and scientific calculator

![Standard mode](images/calculator-standard.png)

![Calculation history](images/calculator-history.png)

![Scientific mode](images/calculator-scientific.png)

![Scientific mode in a narrow window](images/calculator-scientific-narrow.png)

![Application menu](images/calculator-menu.png)

![Settings](images/calculator-settings.png)

![About](images/calculator-about.png)

`luna-calculator` is a lightweight application of the Luna environment on libLuna:
two working modes (**Standard** and **Scientific**) in one window. It does not
require GTK, does not run background services and does not send any data.

## What's inside

| Area | Capabilities |
|---|---|
| **Standard** | `+ − × ÷`, percentages, parentheses, sign change, `Ans`, copying the result |
| **Scientific** | `sin`, `cos`, `tan`, `asin`, `acos`, `atan`, `ln`, `log`, `√`, `x²`, `xʸ`, `1/x`, `x!`, `π`, `e`, `EXP`, `10ˣ`, `DEG`/`RAD` |
| **Preview** | result computed live under the expression, still before `=` |
| **Keyboard** | digits and operators, `Enter`, `Backspace`, `Esc`, `Ctrl+C`/`Ctrl+V`, `Ctrl+H` (history), `Ctrl+,` (settings), `F1` (about) |
| **Menu** | hamburger in the title bar: **History**, **Settings**, **About** |
| **History** | last 100 calculations, clicking inserts the result, **Clear history** button; stored locally |
| **Settings** | angle unit (`DEG`/`RAD`) and startup mode (`Standard`/`Scientific`), saved locally |
| **Parser** | decimal and scientific numbers, implicit multiplication (`2π`, `3(4+5)`), right-associative `^`, factorial and percentages |

## How it works

- The expression is a plain string edited with keys and buttons.
- `=` runs the built-in parser (`src/eval.rs`), which returns a result or a
  readable error (division by zero, missing parenthesis, unknown function).
- `%` is a postfix operator (`50%` = `0.5`), and modulo is `mod`
  (`7 mod 3` = `1`).
- The `DEG`/`RAD` mode applies only to trigonometric functions; the toggle is
  available in the scientific panel and in **Settings**.
- The **About** menu shows the version, a short description and the licence; it
  does not open any pages or send any data.
- The **Startup mode** from Settings is used on the next launch; the current
  mode is changed with the toggle in the title bar.
- After `=`, the next digit starts a new expression, and an operator continues
  calculating on the last result.
- The window starts narrower in standard mode and wider in scientific mode; the
  layout (equation field and keypad) adapts to the current window size.
  `xdg-shell` does not allow the client to force a resize after mapping, so
  after a manual mode change the window keeps its width.

## Privacy

The application does not know the user account and makes no network requests.
Locally it saves the **calculation history** (`history.tsv`, permissions `0600`)
and two preferences (angle unit and startup mode). The history can be cleared
from the history panel; the rest of the state lives in the process memory.

## Files

| Path | Meaning |
|---|---|
| `src/eval.rs` | tokenizer, parser and result formatting |
| `src/app.rs` | calculator state, keys, modes and application loop |
| `src/history.rs` | reading/writing `~/.local/share/luna/calculator/history.tsv` |
| `src/prefs.rs` | reading/writing `~/.config/luna/calculator.conf` |
| `src/ui.rs` | window layout, keypad drawing, menu and event handling |

## Running

```sh
cargo run --manifest-path apps/luna-calculator/Cargo.toml
cargo run --manifest-path apps/luna-calculator/Cargo.toml -- --scientific
cargo test --manifest-path apps/luna-calculator/Cargo.toml --lib
cargo run --manifest-path apps/luna-calculator/Cargo.toml --bin preview
```

Entry point from `eu.luna.Calculator.desktop`; headless previews go to
`docs/images/calculator-{standard,scientific,scientific-narrow,menu,history,settings,about}.png`.
