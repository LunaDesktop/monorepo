//! `xdg-desktop-portal-luna` — natywny backend portali XDG dla środowiska Luna.
//!
//! Proces rejestruje się na sesyjnej magistrali D-Bus jako
//! `org.freedesktop.impl.portal.desktop.luna` i udostępnia dwa interfejsy:
//!
//! * `org.freedesktop.impl.portal.FileChooser` — okno wyboru pliku na libLunie,
//! * `org.freedesktop.impl.portal.Settings` — motyw i kolor akcentu Luny.
//!
//! Okno powstaje dopiero po odebraniu żądania — proces czeka na magistrali
//! w tle, więc kolejne wywołania (np. z Flatpaków) nie płacą kosztu startu.

mod dbus;
mod picker;
mod settings;
mod uri;

use std::error::Error;

fn main() -> Result<(), Box<dyn Error>> {
    libluna_i18n::set_locale(libluna_i18n::preferred_locale());
    libluna_i18n::load_catalogs_from_dirs();

    // Kolejka żądań z magistrali do wątku GUI. `unbounded`, bo `xdg-desktop-portal`
    // może wysłać kolejne żądanie, zanim użytkownik zamknie poprzednie okno.
    let (requests, incoming) = async_channel::unbounded::<picker::PickerRequest>();

    dbus::spawn(requests)?;

    // Wątek główny obsługuje okna po kolei. `run` tworzy nowe połączenie
    // Waylanda dla każdego żądania, więc po zamknięciu okna wracamy tutaj
    // i czekamy na następne — bez trzymania ukrytego okna w tle.
    loop {
        let Ok(request) = incoming.recv_blocking() else {
            break;
        };
        if let Err(err) = picker::run(request) {
            // Żądanie bez odpowiedzi zawiesiłoby klienta — `picker::run` odpowiada
            // „anulowano” także przy błędzie, więc tutaj tylko logujemy.
            eprintln!("xdg-desktop-portal-luna: {err}");
        }
    }
    Ok(())
}
