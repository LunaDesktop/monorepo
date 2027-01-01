# Luna Security — monitor, consent and policy enforcement

`luna-security` is a daemon and CLI tool that answers the question:
**which application is currently using the microphone/camera and where is it sending data?**

The daemon is also a **privilege guard** (the "Mjolnir" layer):
`deny` is no longer just a log entry — it takes away the application's access to the
resource. The backends are described in detail in the "Enforcement" section.

## What it monitors

| Signal | Source |
| --- | --- |
| microphone | PipeWire streams `Stream/Input/Audio`, direct `open("/dev/snd/pcm*c")` |
| camera | PipeWire streams `Stream/Input/Video`, `open("/dev/video*")`, `/dev/media*` |
| network | public addresses from `/proc/net/tcp{,6}`, `udp{,6}` tied to process descriptors |
| application | `.desktop` files (`luna::apps`) by `Exec` name, fallback `comm`/`exe` |

Loopback and private networks (`10/8`, `172.16/12`, `192.168/16`, `169.254/16`,
`fc00::/7`, `fe80::/10`) **do not** trigger consent. System CLI tools
(`curl`, `git`, `pacman`, `ssh`, …) get no modal — their traffic only goes
to the log.

## Commands

```sh
luna-security                      # daemon (także: luna-security daemon)
luna-security status [--json]      # aktywne aplikacje i oczekujące zgody
luna-security watch                # status odświeżany co sekundę
luna-security pending              # tylko prośby o zgodę
luna-security allow <app> [cap]    # cap: mic|camera|network|all (domyślnie network)
luna-security deny  <app> [cap]
luna-security reset <app>          # usuń politykę aplikacji
luna-security log [n]              # ostatnie wpisy dziennika (domyślnie 40)
luna-security scan                 # jednorazowy skan, bez zapisu
luna-security set-enabled on|off   # systemowy włącznik (wymaga roota)
```

`<app>` can be a `.desktop` file name (`firefox`), a display name
(`Firefox`) or a binary (`google-chrome-stable`). Examples:

```sh
luna-security allow firefox                  # sieć
luna-security allow firefox mic,camera
luna-security deny com.play0ad.zeroad all
luna-security reset firefox
```

## Panel and notifications

- **Microphone / camera** icons appear on the panel when an application is actually
  using them. The network icon appears only on an **alert** (a request or a denial),
  not on every allowed connection.
- A red dot = a pending request or activity with a `deny` policy.
- When an application without a decision connects to a public address or wants to use the
  microphone/camera, the shell shows a **"Luna Security" notification**:
  - **Allow** — consent for the current activity only (does not save a policy),
  - **Deny** — denial for the current activity only (the activity is still visible as an alert),
  - **Remember for this app** — a toggle; when enabled, the Allow/Deny choice
    is saved to `~/.config/luna/security.conf`.
- The notification is pinned (it does not expire on its own) and disappears once a decision is made
  or when the application is no longer active. Clicking the toast background does not close it.
- "Just now" decisions last until the application's activity ends (or until the
  daemon restarts); permanent ones go to `~/.config/luna/security.conf`.

## Files

| Path | Role |
| --- | --- |
| `~/.config/luna/security.conf` | permanent `allow`/`deny` policy (+ `freeze_on_ask`) |
| `/etc/luna/security.enabled` | system switch (`1`/`0`; absent = enabled) |
| `$XDG_RUNTIME_DIR/luna-security/state` | snapshot for the shell (TSV) |
| `$XDG_RUNTIME_DIR/luna-security/decision` | decisions from the notification/CLI to be processed |
| `$XDG_RUNTIME_DIR/luna-security/ready` | PID of the running daemon |
| `$XDG_RUNTIME_DIR/luna-security/frozen` | PIDs in `SIGSTOP` (restart resilience) |
| `~/.local/state/luna/security.log` | log of events and decisions |

Format of `security.conf`:

```text
allow=firefox:network,mic
allow=google-chrome:network
deny=com.play0ad.zeroad:network
freeze_on_ask=true
```

`freeze_on_ask` (optional) suspends the process (`SIGSTOP`) the moment
a microphone/camera request appears and resumes it (`SIGCONT`) immediately after
the decision. Luna components and background tools are never frozen.

`state` is a list of TSV lines (`activity` / `prompt`) — easy to read and test
without D-Bus.

## Running in a session

`luna-session` starts `luna-security` in the background alongside `luna-keyring` and `luna-polkit`.
For a manual test:

```sh
XDG_RUNTIME_DIR=/tmp/luna-sec/rt \
XDG_CONFIG_HOME=/tmp/luna-sec/config \
XDG_STATE_HOME=/tmp/luna-sec/state \
luna-security daemon
```

## Enforcement

- **Network** — PIDs of applications with `deny` go into the cgroup v2 `luna-security-deny`,
and an `nftables` rule (`socket cgroupv2 … drop`) drops their outgoing traffic.
Requires `CAP_NET_ADMIN`, `nft` and cgroup v2; without them the daemon logs
`enforce network fallback` and stays a monitor (without crashing the process).
- **Microphone/camera** — an active PipeWire input stream is destroyed
(`pw-cli destroy`) and muted (`wpctl set-mute`). Opening
`/dev/video*` or `/dev/snd/pcm*c` directly despite `deny` ends in `SIGKILL`
(in `freeze_on_ask` mode — in suspension).
- **Restart** — PIDs suspended by the daemon are recorded in
`$XDG_RUNTIME_DIR/luna-security/frozen`; daemon start and shutdown always
send `SIGCONT`, so a crash never leaves processes in `SIGSTOP`.

## Privacy and limitations

- The daemon reads **metadata** (`/proc`, `pw-dump`), not packet contents or audio.
- `deny` blocks a resource only when the daemon has the required system privileges;
otherwise it works as before (alert + log) — the state is visible in
`luna-security status`.
- PipeWire shows streams only for clients that reported `application.process.id`;
when it is missing, we match by `application.name`.
- Applications can open devices through external services (e.g. a portal).
Then we see a PipeWire stream, not the application's descriptor — this is intentional.
- The **Privacy and Security → Privacy monitor** switch in Settings (and
`set-enabled`) changes `/etc/luna/security.enabled` and requires the administrator password.
When disabled, the daemon stays idle, clears state and drops enforcement.
