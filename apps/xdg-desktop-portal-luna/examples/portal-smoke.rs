//! Test dymny portalu `FileChooser` przez **frontend** `xdg-desktop-portal`.
//!
//! Uruchomienie: `cargo run --example portal-smoke`
//!
//! Klient musi pozostać połączony z magistralą przez cały czas życia żądania —
//! `xdg-desktop-portal` anuluje żądanie, gdy proces wywołujący się rozłączy
//! (dlatego `busctl call` nie nadaje się do testu interaktywnego okna).
//! Przykład otwiera okno wyboru pliku, czeka 3 s i je zamyka (`Request.Close`).

use std::collections::HashMap;
use std::error::Error;
use std::time::Duration;

use zbus::blocking::Connection;
use zbus::zvariant::{OwnedObjectPath, OwnedValue};

fn main() -> Result<(), Box<dyn Error>> {
    let connection = Connection::session()?;

    let options: HashMap<String, OwnedValue> = HashMap::new();
    let reply = connection.call_method(
        Some("org.freedesktop.portal.Desktop"),
        "/org/freedesktop/portal/desktop",
        Some("org.freedesktop.portal.FileChooser"),
        "OpenFile",
        &("", "Luna portal smoke test", options),
    )?;
    let handle: OwnedObjectPath = reply.body().deserialize()?;
    println!("OpenFile → {handle}");

    std::thread::sleep(Duration::from_secs(3));

    connection
        .call_method(
            Some("org.freedesktop.portal.Desktop"),
            handle.as_str(),
            Some("org.freedesktop.portal.Request"),
            "Close",
            &(),
        )?
        .body()
        .deserialize::<()>()?;
    println!("Request.Close → ok");

    std::thread::sleep(Duration::from_millis(500));
    Ok(())
}
