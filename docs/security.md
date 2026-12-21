# Luna Security — monitor, zgody i egzekwowanie polityk

`luna-security` to daemon i narzędzie CLI, które odpowiada na pytanie:
**która aplikacja właśnie używa mikrofonu/kamery i gdzie wysyła dane?**

Daemon jest jednocześnie **strażnikiem uprawnień** (warstwa „Mjolnir”):
`deny` nie jest już tylko wpisem w dzienniku — odbiera aplikacji dostęp do
zasobu. Szczegóły backendów opisuje sekcja „Egzekwowanie”.

## Co monitoruje

| Sygnał | Źródło |
| --- | --- |
| mikrofon | strumienie PipeWire `Stream/Input/Audio`, bezpośrednie `open("/dev/snd/pcm*c")` |
| kamera | strumienie PipeWire `Stream/Input/Video`, `open("/dev/video*")`, `/dev/media*` |
| sieć | publiczne adresy z `/proc/net/tcp{,6}`, `udp{,6}` powiązane z deskryptorami procesu |
| aplikacja | pliki `.desktop` (`luna::apps`) po nazwie `Exec`, fallback `comm`/`exe` |

Loopback i sieci prywatne (`10/8`, `172.16/12`, `192.168/16`, `169.254/16`,
`fc00::/7`, `fe80::/10`) **nie** wywołują zgody. Systemowe narzędzia CLI
(`curl`, `git`, `pacman`, `ssh`, …) nie dostają modala — ich ruch trafia tylko
do dziennika.

## Komendy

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

`<app>` może być nazwą pliku `.desktop` (`firefox`), nazwą wyświetlaną
(`Firefox`) albo binarką (`google-chrome-stable`). Przykłady:

```sh
luna-security allow firefox                  # sieć
luna-security allow firefox mic,camera
luna-security deny com.play0ad.zeroad all
luna-security reset firefox
```

## Panel i powiadomienia

- Ikony **mikrofonu / kamery** pojawiają się na pasku, gdy aplikacja faktycznie
  ich używa. Ikona sieci pojawia się tylko przy **alercie** (prośba lub odmowa),
  a nie przy każdym dozwolonym połączeniu.
- Czerwona kropka = oczekująca prośba albo aktywność z polityką `deny`.
- Gdy aplikacja bez decyzji łączy się z publicznym adresem lub chce użyć
  mikrofonu/kamery, powłoka pokazuje **powiadomienie „Luna Security”**:
  - **Zezwól** — zgoda tylko na bieżącą aktywność (nie zapisuje polityki),
  - **Odmów** — odmowa tylko na bieżącą aktywność (aktywność nadal jest widoczna jako alert),
  - **Zapamiętaj dla tej aplikacji** — przełącznik; gdy jest włączony, wybór
    Zezwól/Odmów zostaje zapisany w `~/.config/luna/security.conf`.
- Powiadomienie jest przypięte (nie wygasa samo) i znika po podjęciu decyzji
  albo gdy aplikacja przestanie być aktywna. Kliknięcie w tło toasta nie zamyka go.
- Decyzje „tylko teraz” działają do zakończenia aktywności aplikacji (albo do
  restartu daemona); trwałe trafiają do `~/.config/luna/security.conf`.

## Pliki

| Ścieżka | Rola |
| --- | --- |
| `~/.config/luna/security.conf` | trwała polityka `allow`/`deny` (+ `freeze_on_ask`) |
| `/etc/luna/security.enabled` | systemowy włącznik (`1`/`0`; brak = włączony) |
| `$XDG_RUNTIME_DIR/luna-security/state` | migawka dla powłoki (TSV) |
| `$XDG_RUNTIME_DIR/luna-security/decision` | decyzje z powiadomienia/CLI do przetworzenia |
| `$XDG_RUNTIME_DIR/luna-security/ready` | PID działającego daemona |
| `$XDG_RUNTIME_DIR/luna-security/frozen` | PID-y w `SIGSTOP` (odporność na restart) |
| `~/.local/state/luna/security.log` | dziennik zdarzeń i decyzji |

Format `security.conf`:

```text
allow=firefox:network,mic
allow=google-chrome:network
deny=com.play0ad.zeroad:network
freeze_on_ask=true
```

`freeze_on_ask` (opcjonalny) wstrzymuje proces (`SIGSTOP`) w momencie
pojawienia się prośby o mikrofon/kamerę i wznawia go (`SIGCONT`) natychmiast po
decyzji. Składniki Luny i narzędzia tła nigdy nie są zamrażane.

`state` jest listą linii TSV (`activity` / `prompt`) — łatwo ją czytać i testować
bez D-Busa.

## Uruchamianie w sesji

`luna-session` startuje `luna-security` w tle obok `luna-keyring` i `luna-polkit`.
Do ręcznego testu:

```sh
XDG_RUNTIME_DIR=/tmp/luna-sec/rt \
XDG_CONFIG_HOME=/tmp/luna-sec/config \
XDG_STATE_HOME=/tmp/luna-sec/state \
luna-security daemon
```

## Egzekwowanie

- **Sieć** — PID-y aplikacji z `deny` trafiają do cgroup v2 `luna-security-deny`,
a reguła `nftables` (`socket cgroupv2 … drop`) odrzuca ich ruch wychodzący.
Wymaga `CAP_NET_ADMIN`, `nft` i cgroup v2; bez nich daemon loguje
`enforce network fallback` i pozostaje monitorem (bez wywracania procesu).
- **Mikrofon/kamera** — aktywny strumień wejściowy PipeWire jest niszczony
(`pw-cli destroy`) i wyciszany (`wpctl set-mute`). Bezpośrednie otwarcie
`/dev/video*` lub `/dev/snd/pcm*c` mimo `deny` kończy się `SIGKILL`
(w trybie `freeze_on_ask` — wstrzymaniem).
- **Restart** — PID-y wstrzymane przez daemona są zapisywane w
`$XDG_RUNTIME_DIR/luna-security/frozen`; start i zamknięcie daemona zawsze
wysyłają `SIGCONT`, więc awaria nie zostawia procesów w `SIGSTOP`.

## Prywatność i ograniczenia

- Daemon czyta **metadane** (`/proc`, `pw-dump`), nie treść pakietów ani dźwięk.
- `deny` blokuje zasób tylko, gdy daemon ma wymagane uprawnienia systemowe;
w przeciwnym razie działa jak dotąd (alert + dziennik) — stan widać w
`luna-security status`.
- PipeWire pokazuje strumienie tylko klientów, którzy zgłosili `application.process.id`;
gdy go brak, dopasowujemy po `application.name`.
- Aplikacje mogą otwierać urządzenia przez zewnętrzne usługi (np. portal).
Wtedy widzimy strumień PipeWire, a nie deskryptor aplikacji — to zamierzone.
- Przełącznik **Prywatność → Monitor prywatności** w Ustawieniach (oraz
`set-enabled`) zmienia `/etc/luna/security.enabled` i wymaga hasła administratora.
Po wyłączeniu daemon pozostaje bezczynny, czyści stan i zdejmuje egzekwowanie.
