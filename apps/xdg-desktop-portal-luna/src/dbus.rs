//! Usługa D-Bus backendu portali Luny.
//!
//! Zgodnie ze specyfikacją `xdg-desktop-portal`, backend implementuje
//! `org.freedesktop.impl.portal.FileChooser` oraz
//! `org.freedesktop.impl.portal.Settings` na obiekcie
//! `/org/freedesktop/portal/desktop`. Dla każdego żądania backend eksportuje
//! dodatkowy obiekt `org.freedesktop.impl.portal.Request` pod ścieżką `handle`,
//! dzięki czemu frontend może je anulować metodą `Close()`.
//!
//! Metody są `async`: oczekiwanie na zamknięcie okna nie blokuje wątku
//! wykonawczego zbus, więc `Close()` (i kolejne żądania) są obsługiwane na
//! bieżąco.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use async_channel::Sender;
use libluna_platform::WakeHandle;
use zbus::blocking::Connection;
use zbus::object_server::{ObjectServer, SignalEmitter};
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};
use zbus::{fdo, interface};

use crate::picker::{PickerKind, PickerReply, PickerRequest};
use crate::settings;

/// Nazwa usługi na sesyjnej magistrali.
pub const BUS_NAME: &str = "org.freedesktop.impl.portal.desktop.luna";
/// Obiekt główny backendu (ten sam, którego szuka `xdg-desktop-portal`).
pub const OBJECT_PATH: &str = "/org/freedesktop/portal/desktop";

/// Uchwyt połączenia — musi żyć przez cały czas działania procesu.
static CONNECTION: OnceLock<Connection> = OnceLock::new();

/// Rejestruje backend na sesyjnej magistrali i uruchamia jego pętlę.
pub fn spawn(requests: Sender<PickerRequest>) -> Result<(), Box<dyn std::error::Error>> {
    let connection = zbus::blocking::connection::Builder::session()?
        .name(BUS_NAME)?
        .serve_at(OBJECT_PATH, FileChooser { requests })?
        .serve_at(OBJECT_PATH, Settings)?
        .build()?;
    // `Connection` to uchwyt do współdzielonego stanu. Trzymamy go w `static`,
    // bo po wyjściu z tej funkcji nie ma kto go przechować, a jego upuszczenie
    // zamknęłoby gniazdo magistrali.
    let _ = CONNECTION.set(connection);
    Ok(())
}

/// Wspólna obsługa `OpenFile`/`SaveFile`.
impl FileChooser {
    // Argumenty odpowiadają sygnaturze `FileChooser` portalu (5 pól) plus
    // `&self` i `ObjectServer` — grupowanie ich w strukturę nic nie upraszcza.
    #[allow(clippy::too_many_arguments)]
    async fn choose(
        &self,
        kind: PickerKind,
        handle: OwnedObjectPath,
        app_id: String,
        parent_window: String,
        title: String,
        options: HashMap<String, OwnedValue>,
        server: &ObjectServer,
    ) -> (u32, HashMap<String, OwnedValue>) {
        // `app_id` i `parent_window` są dziś nieużywane: okno portalu nie jest
        // osadzane w oknie aplikacji (brak xdg-foreign), a kontekst aplikacji
        // nie wpływa na wybór pliku.
        let _ = (&app_id, &parent_window);

        let cancel = Arc::new(AtomicBool::new(false));
        // `Close()` budzi pętlę GUI, żeby anulowanie zadziałało natychmiast
        // (bez odpytywania okna co klatkę).
        let wake: Arc<Mutex<Option<WakeHandle>>> = Arc::new(Mutex::new(None));
        let exported = server
            .at(
                handle.as_str(),
                PortalRequest {
                    cancel: cancel.clone(),
                    wake: wake.clone(),
                },
            )
            .await;
        // `false` = obiekt `Request` już istniał (np. powtórzony uchwyt).
        // Nie podmieniamy cudzego anulowania — kończymy błędem.
        if !matches!(exported, Ok(true)) {
            return (2, HashMap::new());
        }

        let (reply_tx, reply_rx) = async_channel::bounded::<PickerReply>(1);
        let request =
            PickerRequest::from_options(kind, title, &options, cancel.clone(), wake, reply_tx);

        let reply = match self.requests.send(request).await {
            Ok(()) => reply_rx.recv().await.ok(),
            // Wątek GUI zniknął — nie ma komu pokazać okna.
            Err(_) => None,
        };
        let _ = server.remove::<PortalRequest, _>(handle.as_str()).await;

        match reply {
            Some(reply) if !reply.cancelled && !cancel.load(Ordering::Relaxed) => {
                let mut results = HashMap::new();
                let uris: Vec<String> = reply
                    .paths
                    .iter()
                    .map(|path| crate::uri::path_to_uri(path))
                    .collect();
                let value = OwnedValue::try_from(Value::from(uris)).expect("lista URI");
                results.insert("uris".to_owned(), value);
                (0, results)
            }
            // 1 = anulowane przez użytkownika (lub `Request.Close`).
            _ => (1, HashMap::new()),
        }
    }
}

/// `org.freedesktop.impl.portal.FileChooser`.
struct FileChooser {
    requests: Sender<PickerRequest>,
}

#[interface(name = "org.freedesktop.impl.portal.FileChooser")]
impl FileChooser {
    /// Wersja interfejsu (3 = obsługa `choice`; my jej nie używamy, ale
    /// frontend pytający o wersję nie dostaje błędu).
    #[zbus(property, name = "version")]
    fn version(&self) -> u32 {
        3
    }

    async fn open_file(
        &self,
        handle: OwnedObjectPath,
        app_id: String,
        parent_window: String,
        title: String,
        options: HashMap<String, OwnedValue>,
        #[zbus(object_server)] server: &ObjectServer,
    ) -> (u32, HashMap<String, OwnedValue>) {
        self.choose(
            PickerKind::Open,
            handle,
            app_id,
            parent_window,
            title,
            options,
            server,
        )
        .await
    }

    async fn save_file(
        &self,
        handle: OwnedObjectPath,
        app_id: String,
        parent_window: String,
        title: String,
        options: HashMap<String, OwnedValue>,
        #[zbus(object_server)] server: &ObjectServer,
    ) -> (u32, HashMap<String, OwnedValue>) {
        self.choose(
            PickerKind::Save,
            handle,
            app_id,
            parent_window,
            title,
            options,
            server,
        )
        .await
    }

    /// `SaveFiles` (zapis wielu plików naraz) nie jest jeszcze obsługiwany.
    async fn save_files(
        &self,
        _handle: OwnedObjectPath,
        _app_id: String,
        _parent_window: String,
        _title: String,
        _options: HashMap<String, OwnedValue>,
    ) -> (u32, HashMap<String, OwnedValue>) {
        (2, HashMap::new())
    }
}

/// Obiekt `Request` eksportowany pod ścieżką `handle`.
struct PortalRequest {
    cancel: Arc<AtomicBool>,
    wake: Arc<Mutex<Option<WakeHandle>>>,
}

#[interface(name = "org.freedesktop.impl.portal.Request")]
impl PortalRequest {
    /// Frontend woła to, gdy aplikacja anuluje żądanie (np. zamknie własne okno).
    fn close(&self) {
        self.cancel.store(true, Ordering::Relaxed);
        let wake = self.wake.lock().ok().and_then(|slot| slot.clone());
        if let Some(wake) = wake {
            wake.wake();
        }
    }
}

/// `org.freedesktop.impl.portal.Settings`.
struct Settings;

#[interface(name = "org.freedesktop.impl.portal.Settings")]
impl Settings {
    async fn read_all(
        &self,
        namespaces: Vec<String>,
    ) -> HashMap<String, HashMap<String, OwnedValue>> {
        settings::read_all(&namespaces)
    }

    async fn read(&self, namespace: String, key: String) -> fdo::Result<OwnedValue> {
        settings::read(&namespace, &key)
            .ok_or_else(|| fdo::Error::UnknownProperty(format!("{namespace}/{key}")))
    }

    /// Sygnał zmiany ustawienia. Na razie nie jest emitowany (brak obserwatora
    /// pliku motywu), ale musi istnieć w introspekcji interfejsu.
    #[zbus(signal)]
    async fn setting_changed(
        emitter: &SignalEmitter<'_>,
        namespace: &str,
        key: &str,
        value: Value<'_>,
    ) -> zbus::Result<()>;
}
