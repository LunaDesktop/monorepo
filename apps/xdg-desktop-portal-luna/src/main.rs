//! `xdg-desktop-portal-luna` — natywny backend portali XDG dla środowiska Luna.
//!
//! Proces rejestruje się na sesyjnej magistrali D-Bus jako
//! `org.freedesktop.impl.portal.desktop.luna` i udostępnia interfejsy portali:
//! `FileChooser`, `AppChooser`, `Access`, `Lockdown`, `Wallpaper`, `Email`,
//! `Account`, `Inhibit`, `Print`, `DynamicLauncher`, `Notification` i `Settings`.
//!
//! Okno powstaje dopiero po odebraniu żądania — proces czeka na magistrali
//! w tle, więc kolejne wywołania (np. z Flatpaków) nie płacą kosztu startu.

mod access;
mod i18n;
mod appchooser;
mod dbus;
mod picker;
mod print_dialog;
mod settings;
mod uri;

use std::cell::RefCell;
use std::error::Error;
use std::rc::Rc;

use libluna_i18n::LunaI18n;

fn main() -> Result<(), Box<dyn Error>> {
    let i18n = Rc::new(RefCell::new(crate::i18n::from_config()));

    // Kolejka żądań z magistrali do wątku GUI. `unbounded`, bo `xdg-desktop-portal`
    // może wysłać kolejne żądanie, zanim użytkownik zamknie poprzednie okno.
    let (requests, incoming) = async_channel::unbounded::<dbus::BackendRequest>();

    dbus::spawn(requests, i18n.borrow().clone())?;

    // Wątek główny obsługuje okna po kolei. `run` tworzy nowe połączenie
    // Waylanda dla każdego żądania, więc po zamknięciu okna wracamy tutaj
    // i czekamy na następne — bez trzymania ukrytego okna w tle.
    loop {
        let Ok(request) = incoming.recv_blocking() else {
            break;
        };
        let result = match request {
            dbus::BackendRequest::Picker(request) => picker::run(request, Rc::clone(&i18n)),
            dbus::BackendRequest::AppChooser(request) => appchooser::run(request, Rc::clone(&i18n)),
            dbus::BackendRequest::Access(request) => access::run(request, Rc::clone(&i18n)),
            dbus::BackendRequest::Print(request) => print_dialog::run(request, Rc::clone(&i18n)),
        };
        if let Err(err) = result {
            // Żądanie bez odpowiedzi zawiesiłoby klienta — `run` odpowiada
            // „anulowano” także przy błędzie, więc tutaj tylko logujemy.
            eprintln!("xdg-desktop-portal-luna: {err}");
        }
    }
    Ok(())
}
