# Luna Time — clock, timer, stopwatch and calendar

![Clock — dark theme](images/clock-clock.png)

![Calendar with events and holidays](images/clock-calendar.png)

`luna-clock` (display name: **Time**) is a lightweight application of the Luna
environment on libLuna: four working pages (Clock, Timer, Stopwatch, Calendar)
plus Settings. It does not require GTK, does not run background services and does
not send any data.

## What's inside

| Area | Capabilities |
|---|---|
| **Clock** | large local clock (12/24 h, seconds), date, zone abbreviation (`CET`, `UTC+02:00`), the next event of the day and **several world clocks** with adding/removing IANA zones |
| **Timer** | any duration (hours/minutes/seconds), quick presets 1–60 min, start/pause/reset, progress bar, notification and sound at the end (the “Timer sound” switch, on by default) |
| **Stopwatch** | start/pause, laps with total time and difference, reset; refreshed every 20 ms |
| **Calendar** | a month with event and holiday dots, day selection, adding/editing/deleting your own events, all-day and minute-long events, `.ics` import/export, private `.ics` subscriptions (read-only) |
| **Settings** | automatic theme at chosen hours, country and holidays, clock format, calendar subscriptions, calendar export/import, privacy information |
| **Widget under the panel** | when the application is closed, a running timer/stopwatch appears as a compact card under the panel; clicking returns to the right `luna-clock` page |

## Interface

The window uses standard libLuna widgets: `HeaderBar` with `ViewSwitcher`, `Card`,
`PreferencesGroup`/`Row` (scrollable settings), `Dialog` (event form, zone/country
picker, `.ics` import), `Toast`, `MenuButton` and the “☰” menu with **Settings**,
**Keyboard shortcuts** and **About**. Date format options open libLuna's standard
dropdown menu (`Menu`/popover) with the current value highlighted.

![Main menu open](images/clock-menu.png)

![Dropdown menu in settings](images/clock-settings-menu.png)

Keyboard shortcuts: `1`–`5` (switching pages), `Tab` (next page), `Space`
(start/pause of the timer and stopwatch, `Today` in the calendar), `T` (today),
`N` (new event), the `←`/`→` arrows (previous/next month), `Ctrl+,` (settings),
`?` (shortcuts), `F1` (about), `Ctrl+Q` (close).

## Privacy

- Events are saved **exclusively locally** in
  `$XDG_DATA_HOME/luna/clock/events.tsv` (by default
  `~/.local/share/luna/clock/events.tsv`), in a simple, readable format
  and with permissions `0600` (owner access only).
- Public holidays are **computed in memory** from built-in rules (fixed dates,
  Easter and movable holidays). The application does not know the user account
  and, apart from an explicit subscription download, makes no network requests.
- **`.ics` subscriptions** (Google Calendar, Outlook, iCloud, Nextcloud…) are
  **read-only** and do not require OAuth or logging in. The subscription address
  is treated like a secret: it lives in `subscriptions.tsv` with permissions
  `0600`, and only the host name is visible in the interface. Only HTTPS is
  allowed, with a size and time limit; downloading happens **only after clicking
  refresh** (no background refresh). Errors do not contain the address, and local
  events are never sent anywhere. Downloaded entries have a globe icon and cannot
  be edited or deleted from the subscription.
- `.ics` import reads the indicated local file. Export saves `calendar.ics` in the
  data directory — no cloud and no telemetry.
- The country is detected from the locale/time zone or chosen manually; the choice
  also stays on the device.

## Automatic theme

In Settings, enable **Automatic theme** and set the hours, e.g. dark from `19`,
light from `7`. The standard system state (`~/.config/luna/system-dark`) is written
by the Luna shell based on `clock.conf`, so the schedule works even after the
application is closed — a running session is enough. All Luna applications read
the same file. This works best when the Luna appearance is set to **Auto** (or
the application uses system mode). The schedule is checked every second; it does
not require root privileges.

## Integration with the panel

The panel reads the **same** events file (without writing) and the holiday country
from `clock.conf` (when no choice is made — detected from the system):

- dots under the days mark events (accent) and holidays (warning colour),
- under the grid you can see the selected day's schedule together with the
  holiday name,
- the **Open calendar** button launches `luna-clock --date YYYY-MM-DD`
  with the selected day.

![Panel — holidays in November](images/luna-popup-calendar-holidays.png)

The panel refreshes the list when the file timestamp changes, so a new event
appears without logging out.

## Timer/stopwatch widget

When you close the application while the timer or stopwatch keeps running,
`luna-shell` draws a compact widget under the panel (top-right corner):

![Timer and stopwatch widget under the panel](images/luna-clock-widget.png)

The timer and stopwatch keep counting based on `active.conf`; clicking the widget
opens `luna-clock --tab timer` or `--tab stopwatch` (and an open application hides
the widget). When the countdown finishes, the widget disappears and the
information goes to the **notification center** (a toast appears when “do not
disturb” mode is not enabled). The state is local and saved with permissions
`0600`. The panel does not show the widget while the application is open.

## Files

| Path | Meaning |
|---|---|
| `~/.config/luna/clock.conf` | preferences (automatic theme, country, zones, format) |
| `~/.local/share/luna/clock/events.tsv` | user events |
| `~/.local/share/luna/clock/active.conf` | state of the active timer/stopwatch for the widget (`0600`) |
| `~/.local/share/luna/clock/calendar.ics` | result of the `.ics` export |

## Running

```sh
cargo run --manifest-path apps/luna-clock/Cargo.toml
cargo run --manifest-path apps/luna-clock/Cargo.toml -- --date 2026-12-24
cargo run --manifest-path apps/luna-clock/Cargo.toml -- --tab stopwatch
```

Tests:

```sh
cargo test --manifest-path apps/luna-clock/Cargo.toml --lib
cargo test --manifest-path luna/Cargo.toml --lib
```
