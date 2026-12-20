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
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

static PORTAL_NOTIFICATIONS: OnceLock<Mutex<HashMap<(String, String), u32>>> = OnceLock::new();

/// Mapa identyfikatora z `org.freedesktop.Notifications` na akcje portalu.
static NOTIFICATION_META: OnceLock<Mutex<HashMap<u32, NotificationMeta>>> = OnceLock::new();

/// Tokeny `PreparePrint` → nazwa drukarki.
static PRINT_TOKENS: OnceLock<Mutex<HashMap<u32, String>>> = OnceLock::new();
static NEXT_PRINT_TOKEN: AtomicU32 = AtomicU32::new(1);

#[derive(Clone)]
struct NotificationMeta {
    app_id: String,
    id: String,
    /// Klucz akcji w serwerze powiadomień → (akcja portalu, opcjonalny target).
    actions: HashMap<String, (String, Option<OwnedValue>)>,
}

use async_channel::Sender;
use libluna_i18n::LunaI18n;
use libluna_platform::WakeHandle;
use zbus::blocking::Connection;
use zbus::object_server::{ObjectServer, SignalEmitter};
use zbus::zvariant::{OwnedFd, OwnedObjectPath, OwnedValue, Value};
use zbus::{fdo, interface};

use crate::access::{AccessReply, AccessRequest};
use crate::appchooser::{AppChoiceReply, AppChoiceRequest};
use crate::picker::{PickerKind, PickerReply, PickerRequest};
use crate::print_dialog::{PrintReply, PrintRequest};
use crate::settings;

/// Żądanie okna GUI odbierane przez wątek główny portalu.
pub enum BackendRequest {
    Picker(PickerRequest),
    AppChooser(AppChoiceRequest),
    Access(AccessRequest),
    Print(PrintRequest),
}

fn option_string(options: &HashMap<String, OwnedValue>, key: &str) -> Option<String> {
    options
        .get(key)
        .and_then(|value| value.downcast_ref::<&str>().ok())
        .map(str::to_owned)
}

fn option_strings(options: &HashMap<String, OwnedValue>, key: &str) -> Vec<String> {
    let Some(value) = options.get(key) else {
        return Vec::new();
    };
    if let Ok(text) = value.downcast_ref::<&str>() {
        return vec![text.to_owned()];
    }
    Vec::<String>::try_from(value.clone()).unwrap_or_default()
}

/// Nazwa usługi na sesyjnej magistrali.
pub const BUS_NAME: &str = "org.freedesktop.impl.portal.desktop.luna";
/// Obiekt główny backendu (ten sam, którego szuka `xdg-desktop-portal`).
pub const OBJECT_PATH: &str = "/org/freedesktop/portal/desktop";

/// Uchwyt połączenia — musi żyć przez cały czas działania procesu.
static CONNECTION: OnceLock<Connection> = OnceLock::new();

fn translate(i18n: &Mutex<LunaI18n>, key: &str) -> String {
    match i18n.lock() {
        Ok(mut runtime) => {
            runtime.poll_config();
            runtime.tr(key).to_owned()
        }
        Err(_) => key.to_owned(),
    }
}

/// Rejestruje backend na sesyjnej magistrali i uruchamia jego pętlę.
pub fn spawn(
    requests: Sender<BackendRequest>,
    i18n: LunaI18n,
) -> Result<(), Box<dyn std::error::Error>> {
    let connection = zbus::blocking::connection::Builder::session()?
        .name(BUS_NAME)?
        .serve_at(
            OBJECT_PATH,
            FileChooser {
                requests: requests.clone(),
            },
        )?
        .serve_at(
            OBJECT_PATH,
            AppChooser {
                requests: requests.clone(),
            },
        )?
        .serve_at(
            OBJECT_PATH,
            Access {
                requests: requests.clone(),
            },
        )?
        .serve_at(OBJECT_PATH, Lockdown::new())?
        .serve_at(OBJECT_PATH, Wallpaper)?
        .serve_at(OBJECT_PATH, Email)?
        .serve_at(
            OBJECT_PATH,
            Account {
                requests: requests.clone(),
                i18n: Mutex::new(i18n.clone()),
            },
        )?
        .serve_at(OBJECT_PATH, Inhibit)?
        .serve_at(
            OBJECT_PATH,
            Print {
                requests: requests.clone(),
            },
        )?
        .serve_at(
            OBJECT_PATH,
            DynamicLauncher {
                requests: requests.clone(),
                i18n: Mutex::new(i18n.clone()),
            },
        )?
        .serve_at(
            OBJECT_PATH,
            Notification {
                i18n: Mutex::new(i18n),
            },
        )?
        .serve_at(OBJECT_PATH, Settings)?
        .build()?;
    // `Connection` to uchwyt do współdzielonego stanu. Trzymamy go w `static`,
    // bo po wyjściu z tej funkcji nie ma kto go przechować, a jego upuszczenie
    // zamknęłoby gniazdo magistrali.
    let listener_connection = connection.clone();
    let settings_connection = connection.clone();
    let _ = CONNECTION.set(connection);
    spawn_action_listener(listener_connection);
    spawn_settings_watcher(settings_connection);
    Ok(())
}

/// Obserwuje `theme.conf` i emituje `SettingChanged` dla zmienionych kluczy.
///
/// `ThemeSettings::load()` czyta mały plik; odczyt co pół sekundy jest tani
/// i nie wymaga dodatkowej zależności ani inotify.
fn spawn_settings_watcher(connection: Connection) {
    std::thread::spawn(move || {
        let mut previous = settings::appearance_snapshot();
        loop {
            std::thread::sleep(Duration::from_millis(500));
            let current = settings::appearance_snapshot();
            let changed: Vec<usize> = current
                .iter()
                .zip(previous.iter())
                .enumerate()
                .filter_map(|(index, (now, before))| (now.1 != before.1).then_some(index))
                .collect();
            if changed.is_empty() {
                continue;
            }
            let Ok(emitter) = SignalEmitter::new(connection.inner(), OBJECT_PATH) else {
                previous = current;
                continue;
            };
            for index in changed {
                let (key, value) = &current[index];
                let _ = zbus::block_on(Settings::setting_changed(
                    &emitter,
                    settings::APPEARANCE,
                    key,
                    Value::from(value.clone()),
                ));
            }
            previous = current;
        }
    });
}

/// Nasłuchuje `ActionInvoked` z serwera powiadomień i przekazuje je jako
/// sygnał portalu (`org.freedesktop.impl.portal.Notification`).
fn spawn_action_listener(connection: Connection) {
    std::thread::spawn(move || loop {
        let Ok(proxy) = zbus::blocking::Proxy::new(
            &connection,
            "org.freedesktop.Notifications",
            "/org/freedesktop/Notifications",
            "org.freedesktop.Notifications",
        ) else {
            std::thread::sleep(Duration::from_secs(1));
            continue;
        };
        let Ok(signals) = proxy.receive_signal("ActionInvoked") else {
            std::thread::sleep(Duration::from_secs(1));
            continue;
        };
        for message in signals {
            let Ok((notification_id, key)) = message.body().deserialize::<(u32, String)>() else {
                continue;
            };
            let found = NOTIFICATION_META
                .get_or_init(|| Mutex::new(HashMap::new()))
                .lock()
                .ok()
                .and_then(|metas| {
                    let meta = metas.get(&notification_id)?;
                    let (action, target) = meta.actions.get(&key)?;
                    Some((
                        meta.app_id.clone(),
                        meta.id.clone(),
                        action.clone(),
                        target.clone(),
                    ))
                });
            let Some((app_id, id, action, target)) = found else {
                continue;
            };
            let parameter: Vec<OwnedValue> = target.into_iter().collect();
            if let Ok(emitter) = SignalEmitter::new(connection.inner(), OBJECT_PATH) {
                let _ = zbus::block_on(Notification::action_invoked(
                    &emitter, &app_id, &id, &action, parameter,
                ));
            }
        }
        std::thread::sleep(Duration::from_secs(1));
    });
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

        let reply = match self.requests.send(BackendRequest::Picker(request)).await {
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
    requests: Sender<BackendRequest>,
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

    async fn save_files(
        &self,
        handle: OwnedObjectPath,
        app_id: String,
        parent_window: String,
        title: String,
        options: HashMap<String, OwnedValue>,
        #[zbus(object_server)] server: &ObjectServer,
    ) -> (u32, HashMap<String, OwnedValue>) {
        self.choose(
            PickerKind::SaveFiles,
            handle,
            app_id,
            parent_window,
            title,
            options,
            server,
        )
        .await
    }
}

/// `org.freedesktop.impl.portal.AppChooser`.
struct AppChooser {
    requests: Sender<BackendRequest>,
}

#[interface(name = "org.freedesktop.impl.portal.AppChooser")]
impl AppChooser {
    #[zbus(property, name = "version")]
    fn version(&self) -> u32 {
        2
    }

    async fn choose_application(
        &self,
        handle: OwnedObjectPath,
        app_id: String,
        parent_window: String,
        choices: Vec<String>,
        options: HashMap<String, OwnedValue>,
        #[zbus(object_server)] server: &ObjectServer,
    ) -> (u32, HashMap<String, OwnedValue>) {
        let cancel = Arc::new(AtomicBool::new(false));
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
        if !matches!(exported, Ok(true)) {
            return (2, HashMap::new());
        }
        let (reply_tx, reply_rx) = async_channel::bounded::<AppChoiceReply>(1);
        let request = AppChoiceRequest::from_options(
            app_id,
            parent_window,
            choices,
            &options,
            cancel.clone(),
            wake,
            reply_tx,
        );
        let reply = match self
            .requests
            .send(BackendRequest::AppChooser(request))
            .await
        {
            Ok(()) => reply_rx.recv().await.ok(),
            Err(_) => None,
        };
        let _ = server.remove::<PortalRequest, _>(handle.as_str()).await;
        match reply {
            Some(reply) if !reply.cancelled && !cancel.load(Ordering::Relaxed) => {
                let mut results = HashMap::new();
                if let Some(choice) = reply.choice {
                    if let Ok(value) = OwnedValue::try_from(Value::from(choice)) {
                        results.insert("choice".to_owned(), value);
                    }
                }
                if let Some(token) = reply.activation_token {
                    if let Ok(value) = OwnedValue::try_from(Value::from(token)) {
                        results.insert("activation_token".to_owned(), value);
                    }
                }
                (0, results)
            }
            _ => (1, HashMap::new()),
        }
    }

    async fn update_choices(&self, _handle: OwnedObjectPath, _choices: Vec<String>) {}
}

/// `org.freedesktop.impl.portal.Access`.
struct Access {
    requests: Sender<BackendRequest>,
}

#[interface(name = "org.freedesktop.impl.portal.Access")]
impl Access {
    #[allow(clippy::too_many_arguments)]
    async fn access_dialog(
        &self,
        handle: OwnedObjectPath,
        app_id: String,
        parent_window: String,
        title: String,
        subtitle: String,
        body: String,
        options: HashMap<String, OwnedValue>,
        #[zbus(object_server)] server: &ObjectServer,
    ) -> (u32, HashMap<String, OwnedValue>) {
        let _ = (&app_id, &parent_window);
        let cancel = Arc::new(AtomicBool::new(false));
        let wake: Arc<Mutex<Option<WakeHandle>>> = Arc::new(Mutex::new(None));
        if !matches!(
            server
                .at(
                    handle.as_str(),
                    PortalRequest {
                        cancel: cancel.clone(),
                        wake: wake.clone(),
                    },
                )
                .await,
            Ok(true)
        ) {
            return (2, HashMap::new());
        }
        let (reply_tx, reply_rx) = async_channel::bounded::<AccessReply>(1);
        let request = AccessRequest {
            title,
            subtitle,
            body,
            deny_label: option_string(&options, "deny_label").unwrap_or_default(),
            grant_label: option_string(&options, "grant_label").unwrap_or_default(),
            cancel: cancel.clone(),
            wake,
            reply: reply_tx,
        };
        let reply = match self.requests.send(BackendRequest::Access(request)).await {
            Ok(()) => reply_rx.recv().await.ok(),
            Err(_) => None,
        };
        let _ = server.remove::<PortalRequest, _>(handle.as_str()).await;
        if cancel.load(Ordering::Relaxed) {
            return (1, HashMap::new());
        }
        match reply {
            Some(reply) if !reply.cancelled && reply.granted => (0, HashMap::new()),
            _ => (1, HashMap::new()),
        }
    }
}

/// Stan blokad (`org.freedesktop.impl.portal.Lockdown`).
struct Lockdown {
    inner: Mutex<LockdownState>,
}

#[derive(Default)]
struct LockdownState {
    printing: bool,
    save_to_disk: bool,
    app_handlers: bool,
    location: bool,
    camera: bool,
    microphone: bool,
    sound_output: bool,
}

impl Lockdown {
    fn new() -> Self {
        Self {
            inner: Mutex::new(LockdownState::default()),
        }
    }
}

#[interface(name = "org.freedesktop.impl.portal.Lockdown")]
impl Lockdown {
    #[zbus(property, name = "disable-printing")]
    fn disable_printing(&self) -> bool {
        self.inner.lock().map(|s| s.printing).unwrap_or(false)
    }
    #[zbus(property, name = "disable-printing")]
    fn set_disable_printing(&self, value: bool) {
        if let Ok(mut s) = self.inner.lock() {
            s.printing = value;
        }
    }
    #[zbus(property, name = "disable-save-to-disk")]
    fn disable_save_to_disk(&self) -> bool {
        self.inner.lock().map(|s| s.save_to_disk).unwrap_or(false)
    }
    #[zbus(property, name = "disable-save-to-disk")]
    fn set_disable_save_to_disk(&self, value: bool) {
        if let Ok(mut s) = self.inner.lock() {
            s.save_to_disk = value;
        }
    }
    #[zbus(property, name = "disable-application-handlers")]
    fn disable_application_handlers(&self) -> bool {
        self.inner.lock().map(|s| s.app_handlers).unwrap_or(false)
    }
    #[zbus(property, name = "disable-application-handlers")]
    fn set_disable_application_handlers(&self, value: bool) {
        if let Ok(mut s) = self.inner.lock() {
            s.app_handlers = value;
        }
    }
    #[zbus(property, name = "disable-location")]
    fn disable_location(&self) -> bool {
        self.inner.lock().map(|s| s.location).unwrap_or(false)
    }
    #[zbus(property, name = "disable-location")]
    fn set_disable_location(&self, value: bool) {
        if let Ok(mut s) = self.inner.lock() {
            s.location = value;
        }
    }
    #[zbus(property, name = "disable-camera")]
    fn disable_camera(&self) -> bool {
        self.inner.lock().map(|s| s.camera).unwrap_or(false)
    }
    #[zbus(property, name = "disable-camera")]
    fn set_disable_camera(&self, value: bool) {
        if let Ok(mut s) = self.inner.lock() {
            s.camera = value;
        }
    }
    #[zbus(property, name = "disable-microphone")]
    fn disable_microphone(&self) -> bool {
        self.inner.lock().map(|s| s.microphone).unwrap_or(false)
    }
    #[zbus(property, name = "disable-microphone")]
    fn set_disable_microphone(&self, value: bool) {
        if let Ok(mut s) = self.inner.lock() {
            s.microphone = value;
        }
    }
    #[zbus(property, name = "disable-sound-output")]
    fn disable_sound_output(&self) -> bool {
        self.inner.lock().map(|s| s.sound_output).unwrap_or(false)
    }
    #[zbus(property, name = "disable-sound-output")]
    fn set_disable_sound_output(&self, value: bool) {
        if let Ok(mut s) = self.inner.lock() {
            s.sound_output = value;
        }
    }
}

/// `org.freedesktop.impl.portal.Wallpaper`.
struct Wallpaper;

#[interface(name = "org.freedesktop.impl.portal.Wallpaper")]
impl Wallpaper {
    async fn set_wallpaper_uri(
        &self,
        _handle: OwnedObjectPath,
        _app_id: String,
        _parent_window: String,
        uri: String,
        _options: HashMap<String, OwnedValue>,
    ) -> u32 {
        let Some(path) = crate::uri::uri_to_path(&uri) else {
            return 2;
        };
        if !path.is_file() {
            return 2;
        }
        match libluna_render::wallpaper::write_config(&path) {
            Ok(()) => 0,
            Err(_) => 2,
        }
    }
}

/// `org.freedesktop.impl.portal.Email`.
struct Email;

#[interface(name = "org.freedesktop.impl.portal.Email")]
impl Email {
    async fn compose_email(
        &self,
        _handle: OwnedObjectPath,
        _app_id: String,
        _parent_window: String,
        options: HashMap<String, OwnedValue>,
    ) -> (u32, HashMap<String, OwnedValue>) {
        let mut args = vec!["--compose".to_owned()];
        let mut to = Vec::new();
        if let Some(address) = option_string(&options, "address") {
            to.push(address);
        }
        to.extend(option_strings(&options, "addresses"));
        if !to.is_empty() {
            args.extend(["--to".to_owned(), to.join(", ")]);
        }
        let cc = option_strings(&options, "cc");
        if !cc.is_empty() {
            args.extend(["--cc".to_owned(), cc.join(", ")]);
        }
        let bcc = option_strings(&options, "bcc");
        if !bcc.is_empty() {
            args.extend(["--bcc".to_owned(), bcc.join(", ")]);
        }
        if let Some(subject) = option_string(&options, "subject") {
            args.extend(["--subject".to_owned(), subject]);
        }
        if let Some(body) = option_string(&options, "body") {
            args.extend(["--body".to_owned(), body]);
        }
        for uri in option_strings(&options, "attachments") {
            if let Some(path) = crate::uri::uri_to_path(&uri) {
                args.extend(["--attach".to_owned(), path.display().to_string()]);
            }
        }
        match std::process::Command::new("luna-email").args(&args).spawn() {
            Ok(_) => (0, HashMap::new()),
            Err(_) => (2, HashMap::new()),
        }
    }
}

/// `org.freedesktop.impl.portal.Account`.
struct Account {
    requests: Sender<BackendRequest>,
    i18n: Mutex<LunaI18n>,
}

#[interface(name = "org.freedesktop.impl.portal.Account")]
impl Account {
    async fn get_user_information(
        &self,
        handle: OwnedObjectPath,
        app_id: String,
        _window: String,
        options: HashMap<String, OwnedValue>,
        #[zbus(object_server)] server: &ObjectServer,
    ) -> (u32, HashMap<String, OwnedValue>) {
        let cancel = Arc::new(AtomicBool::new(false));
        let wake: Arc<Mutex<Option<WakeHandle>>> = Arc::new(Mutex::new(None));
        if !matches!(
            server
                .at(
                    handle.as_str(),
                    PortalRequest {
                        cancel: cancel.clone(),
                        wake: wake.clone(),
                    },
                )
                .await,
            Ok(true)
        ) {
            return (2, HashMap::new());
        }
        let reason = option_string(&options, "reason").unwrap_or_else(|| {
            let key = "Allow {app_id} to access your basic account information?";
            translate(&self.i18n, key).replace("{app_id}", &app_id)
        });
        let (reply_tx, reply_rx) = async_channel::bounded::<AccessReply>(1);
        let request = AccessRequest {
            title: translate(&self.i18n, "Share account information"),
            subtitle: app_id.clone(),
            body: reason,
            deny_label: String::new(),
            grant_label: String::new(),
            cancel: cancel.clone(),
            wake,
            reply: reply_tx,
        };
        let reply = match self.requests.send(BackendRequest::Access(request)).await {
            Ok(()) => reply_rx.recv().await.ok(),
            Err(_) => None,
        };
        let _ = server.remove::<PortalRequest, _>(handle.as_str()).await;
        let granted = matches!(reply, Some(reply) if !reply.cancelled && reply.granted)
            && !cancel.load(Ordering::Relaxed);
        if !granted {
            return (1, HashMap::new());
        }
        let login = std::env::var("USER")
            .or_else(|_| std::env::var("LOGNAME"))
            .unwrap_or_default();
        let full_name = libluna_services::accounts::local_users()
            .into_iter()
            .find(|user| user.login == login)
            .map(|user| user.full_name)
            .filter(|name| !name.trim().is_empty())
            .unwrap_or_else(|| login.clone());
        let mut results = HashMap::new();
        if let Ok(value) = OwnedValue::try_from(Value::from(login.clone())) {
            results.insert("id".to_owned(), value);
        }
        if let Ok(value) = OwnedValue::try_from(Value::from(full_name)) {
            results.insert("name".to_owned(), value);
        }
        if let Some(avatar) = libluna_services::accounts::avatar_path(&login) {
            if let Ok(value) = OwnedValue::try_from(Value::from(crate::uri::path_to_uri(&avatar))) {
                results.insert("image".to_owned(), value);
            }
        }
        (0, results)
    }
}

/// `org.freedesktop.impl.portal.Inhibit`.
struct Inhibit;

#[interface(name = "org.freedesktop.impl.portal.Inhibit")]
impl Inhibit {
    async fn inhibit(
        &self,
        handle: OwnedObjectPath,
        _app_id: String,
        _window: String,
        _flags: u32,
        _options: HashMap<String, OwnedValue>,
        #[zbus(object_server)] server: &ObjectServer,
    ) {
        let _ = server
            .at(
                handle.as_str(),
                PortalRequest {
                    cancel: Arc::new(AtomicBool::new(false)),
                    wake: Arc::new(Mutex::new(None)),
                },
            )
            .await;
    }

    async fn create_monitor(
        &self,
        _handle: OwnedObjectPath,
        _session_handle: OwnedObjectPath,
        _app_id: String,
        _window: String,
    ) -> u32 {
        0
    }

    async fn query_end_response(&self, _session_handle: OwnedObjectPath) {}

    #[zbus(signal)]
    async fn state_changed(
        emitter: &SignalEmitter<'_>,
        session_handle: OwnedObjectPath,
        state: HashMap<String, OwnedValue>,
    ) -> zbus::Result<()>;
}

/// `org.freedesktop.impl.portal.Print`.
struct Print {
    requests: Sender<BackendRequest>,
}

impl Print {
    async fn choose_printer(
        &self,
        handle: OwnedObjectPath,
        title: String,
        server: &ObjectServer,
    ) -> Option<String> {
        let cancel = Arc::new(AtomicBool::new(false));
        let wake: Arc<Mutex<Option<WakeHandle>>> = Arc::new(Mutex::new(None));
        if !matches!(
            server
                .at(
                    handle.as_str(),
                    PortalRequest {
                        cancel: cancel.clone(),
                        wake: wake.clone(),
                    },
                )
                .await,
            Ok(true)
        ) {
            return None;
        }
        let (reply_tx, reply_rx) = async_channel::bounded::<PrintReply>(1);
        let request = PrintRequest {
            title,
            cancel: cancel.clone(),
            wake,
            reply: reply_tx,
        };
        let reply = match self.requests.send(BackendRequest::Print(request)).await {
            Ok(()) => reply_rx.recv().await.ok(),
            Err(_) => None,
        };
        let _ = server.remove::<PortalRequest, _>(handle.as_str()).await;
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        match reply {
            Some(reply) if !reply.cancelled => reply.printer,
            _ => None,
        }
    }
}

#[interface(name = "org.freedesktop.impl.portal.Print")]
impl Print {
    #[allow(clippy::too_many_arguments)]
    async fn prepare_print(
        &self,
        handle: OwnedObjectPath,
        _app_id: String,
        _parent_window: String,
        title: String,
        _settings: HashMap<String, OwnedValue>,
        _page_setup: HashMap<String, OwnedValue>,
        _options: HashMap<String, OwnedValue>,
        #[zbus(object_server)] server: &ObjectServer,
    ) -> (u32, HashMap<String, OwnedValue>) {
        let Some(printer) = self.choose_printer(handle, title, server).await else {
            return (1, HashMap::new());
        };
        let token = NEXT_PRINT_TOKEN.fetch_add(1, Ordering::Relaxed);
        if let Ok(mut tokens) = PRINT_TOKENS
            .get_or_init(|| Mutex::new(HashMap::new()))
            .lock()
        {
            tokens.insert(token, printer.clone());
        }
        let mut settings = HashMap::new();
        if let Ok(value) = OwnedValue::try_from(Value::from(printer)) {
            settings.insert("printer".to_owned(), value);
        }
        let mut results = HashMap::new();
        if let Ok(value) = OwnedValue::try_from(Value::from(token)) {
            results.insert("token".to_owned(), value);
        }
        if let Ok(value) = OwnedValue::try_from(Value::from(settings)) {
            results.insert("settings".to_owned(), value);
        }
        let page_setup: HashMap<String, OwnedValue> = HashMap::new();
        if let Ok(value) = OwnedValue::try_from(Value::from(page_setup)) {
            results.insert("page-setup".to_owned(), value);
        }
        (0, results)
    }

    #[allow(clippy::too_many_arguments)]
    async fn print(
        &self,
        handle: OwnedObjectPath,
        _app_id: String,
        _parent_window: String,
        title: String,
        fd: OwnedFd,
        options: HashMap<String, OwnedValue>,
        #[zbus(object_server)] server: &ObjectServer,
    ) -> (u32, HashMap<String, OwnedValue>) {
        let token = options
            .get("token")
            .and_then(|value| u32::try_from(value.clone()).ok());
        let stored = token.and_then(|token| {
            PRINT_TOKENS
                .get_or_init(|| Mutex::new(HashMap::new()))
                .lock()
                .ok()
                .and_then(|mut tokens| tokens.remove(&token))
        });
        if let Some(printer) = stored {
            let _ = server
                .at(
                    handle.as_str(),
                    PortalRequest {
                        cancel: Arc::new(AtomicBool::new(false)),
                        wake: Arc::new(Mutex::new(None)),
                    },
                )
                .await;
            let result = submit_print_job(printer, title, fd).await;
            let _ = server.remove::<PortalRequest, _>(handle.as_str()).await;
            return result;
        }
        let printer = match self.choose_printer(handle, title.clone(), server).await {
            Some(printer) => printer,
            None => return (1, HashMap::new()),
        };
        submit_print_job(printer, title, fd).await
    }
}

async fn submit_print_job(
    printer: String,
    title: String,
    fd: OwnedFd,
) -> (u32, HashMap<String, OwnedValue>) {
    let file = std::fs::File::from(std::os::fd::OwnedFd::from(fd));
    let (tx, rx) = async_channel::bounded::<Result<(), String>>(1);
    std::thread::spawn(move || {
        let result = libluna_services::printers::submit_reader(&printer, &title, file);
        let _ = tx.send_blocking(result);
    });
    match rx.recv().await {
        Ok(Ok(())) => (0, HashMap::new()),
        Ok(Err(err)) => {
            eprintln!("xdg-desktop-portal-luna: print: {err}");
            (2, HashMap::new())
        }
        Err(_) => (2, HashMap::new()),
    }
}

/// `org.freedesktop.impl.portal.DynamicLauncher`.
struct DynamicLauncher {
    requests: Sender<BackendRequest>,
    i18n: Mutex<LunaI18n>,
}

#[interface(name = "org.freedesktop.impl.portal.DynamicLauncher")]
impl DynamicLauncher {
    #[zbus(property, name = "version")]
    fn version(&self) -> u32 {
        1
    }

    #[zbus(property, name = "SupportedLauncherTypes")]
    fn supported_launcher_types(&self) -> u32 {
        3
    }

    async fn prepare_install(
        &self,
        handle: OwnedObjectPath,
        app_id: String,
        _parent_window: String,
        name: String,
        icon: Value<'_>,
        _options: HashMap<String, OwnedValue>,
        #[zbus(object_server)] server: &ObjectServer,
    ) -> (u32, HashMap<String, OwnedValue>) {
        let icon_owned = OwnedValue::try_from(icon.try_clone().unwrap_or_else(|_| Value::from("")));
        let cancel = Arc::new(AtomicBool::new(false));
        let wake: Arc<Mutex<Option<WakeHandle>>> = Arc::new(Mutex::new(None));
        if !matches!(
            server
                .at(
                    handle.as_str(),
                    PortalRequest {
                        cancel: cancel.clone(),
                        wake: wake.clone(),
                    },
                )
                .await,
            Ok(true)
        ) {
            return (2, HashMap::new());
        }
        let (reply_tx, reply_rx) = async_channel::bounded::<AccessReply>(1);
        let request = AccessRequest {
            title: translate(&self.i18n, "Install launcher"),
            subtitle: app_id.clone(),
            body: format!(
                "{}: {name}",
                translate(&self.i18n, "Allow this application to add a launcher")
            ),
            deny_label: String::new(),
            grant_label: String::new(),
            cancel: cancel.clone(),
            wake,
            reply: reply_tx,
        };
        let reply = match self.requests.send(BackendRequest::Access(request)).await {
            Ok(()) => reply_rx.recv().await.ok(),
            Err(_) => None,
        };
        let _ = server.remove::<PortalRequest, _>(handle.as_str()).await;
        if cancel.load(Ordering::Relaxed) {
            return (1, HashMap::new());
        }
        let granted = matches!(reply, Some(reply) if !reply.cancelled && reply.granted);
        if !granted {
            return (1, HashMap::new());
        }
        let mut results = HashMap::new();
        if let Ok(value) = OwnedValue::try_from(Value::from(name)) {
            results.insert("name".to_owned(), value);
        }
        if let Ok(value) = icon_owned {
            results.insert("icon".to_owned(), value);
        }
        (0, results)
    }

    async fn request_install_token(
        &self,
        _app_id: String,
        _options: HashMap<String, OwnedValue>,
    ) -> u32 {
        1
    }
}

/// `org.freedesktop.impl.portal.Notification`.
struct Notification {
    i18n: Mutex<LunaI18n>,
}

fn notification_icon(value: &OwnedValue) -> Option<String> {
    match &**value {
        Value::Str(text) => Some(text.to_string()),
        Value::Value(inner) => notification_icon_owned(inner),
        Value::Structure(structure) => {
            let fields = structure.fields();
            let kind = fields.first().and_then(|field| match field {
                Value::Str(text) => Some(text.as_str()),
                _ => None,
            })?;
            if kind != "themed" {
                return None;
            }
            let Value::Array(names) = fields.get(1)? else {
                return None;
            };
            names.iter().find_map(|name| match name {
                Value::Str(text) if !text.trim().is_empty() => Some(text.to_string()),
                _ => None,
            })
        }
        _ => None,
    }
}

fn notification_icon_owned(value: &Value<'_>) -> Option<String> {
    match value {
        Value::Str(text) => Some(text.to_string()),
        Value::Structure(structure) => {
            let fields = structure.fields();
            let kind = fields.first().and_then(|field| match field {
                Value::Str(text) => Some(text.as_str()),
                _ => None,
            })?;
            if kind != "themed" {
                return None;
            }
            let Value::Array(names) = fields.get(1)? else {
                return None;
            };
            names.iter().find_map(|name| match name {
                Value::Str(text) if !text.trim().is_empty() => Some(text.to_string()),
                _ => None,
            })
        }
        _ => None,
    }
}

#[interface(name = "org.freedesktop.impl.portal.Notification")]
impl Notification {
    #[zbus(property, name = "version")]
    fn version(&self) -> u32 {
        2
    }

    #[zbus(property, name = "SupportedOptions")]
    fn supported_options(&self) -> HashMap<String, OwnedValue> {
        HashMap::new()
    }

    async fn add_notification(
        &self,
        app_id: String,
        id: String,
        notification: HashMap<String, OwnedValue>,
    ) -> fdo::Result<()> {
        let summary = option_string(&notification, "title").unwrap_or_default();
        let body = option_string(&notification, "body")
            .filter(|text| !text.trim().is_empty())
            .or_else(|| option_string(&notification, "markup-body"))
            .unwrap_or_default();
        let icon = notification
            .get("icon")
            .and_then(notification_icon)
            .unwrap_or_default();
        let mut notify_actions: Vec<String> = Vec::new();
        let mut action_map: HashMap<String, (String, Option<OwnedValue>)> = HashMap::new();
        if let Some(value) = notification.get("buttons").cloned() {
            if let Ok(buttons) = Vec::<HashMap<String, OwnedValue>>::try_from(value) {
                for button in buttons {
                    let Some(action) = option_string(&button, "action") else {
                        continue;
                    };
                    let Some(label) = option_string(&button, "label") else {
                        continue;
                    };
                    if action.trim().is_empty() || label.trim().is_empty() {
                        continue;
                    }
                    let target = button.get("target").cloned();
                    notify_actions.push(action.clone());
                    notify_actions.push(label);
                    action_map.insert(action.clone(), (action, target));
                }
            }
        }
        if let Some(action) = option_string(&notification, "default-action") {
            if !action.trim().is_empty() {
                let target = notification.get("default-action-target").cloned();
                notify_actions.push("default".to_owned());
                notify_actions.push(translate(&self.i18n, "Open"));
                action_map.insert("default".to_owned(), (action, target));
            }
        }
        let mut hints: HashMap<String, OwnedValue> = HashMap::new();
        let priority = option_string(&notification, "priority").unwrap_or_default();
        let urgency: u8 = match priority.as_str() {
            "low" => 0,
            "high" | "urgent" => 2,
            _ => 1,
        };
        if let Ok(value) = OwnedValue::try_from(Value::from(urgency)) {
            hints.insert("urgency".to_owned(), value);
        }
        if !app_id.trim().is_empty() {
            let entry = if app_id.ends_with(".desktop") {
                app_id.clone()
            } else {
                format!("{app_id}.desktop")
            };
            if let Ok(value) = OwnedValue::try_from(Value::from(entry)) {
                hints.insert("desktop-entry".to_owned(), value);
            }
        }
        let display = option_strings(&notification, "display-hint");
        let expire_ms = if display.iter().any(|hint| hint == "persistent") {
            0
        } else {
            -1
        };
        let map = PORTAL_NOTIFICATIONS.get_or_init(|| Mutex::new(HashMap::new()));
        let replaces_id = map
            .lock()
            .ok()
            .and_then(|ids| ids.get(&(app_id.clone(), id.clone())).copied())
            .unwrap_or(0);
        let conn = zbus::Connection::session()
            .await
            .map_err(|err| fdo::Error::Failed(err.to_string()))?;
        let reply = conn
            .call_method(
                Some("org.freedesktop.Notifications"),
                "/org/freedesktop/Notifications",
                Some("org.freedesktop.Notifications"),
                "Notify",
                &(
                    app_id.clone(),
                    replaces_id,
                    icon,
                    summary,
                    body,
                    notify_actions,
                    hints,
                    expire_ms,
                ),
            )
            .await
            .map_err(|err| fdo::Error::Failed(err.to_string()))?;
        let new_id: u32 = reply
            .body()
            .deserialize()
            .map_err(|err| fdo::Error::Failed(err.to_string()))?;
        let old = if let Ok(mut ids) = map.lock() {
            ids.insert((app_id.clone(), id.clone()), new_id)
        } else {
            None
        };
        if let Ok(mut metas) = NOTIFICATION_META
            .get_or_init(|| Mutex::new(HashMap::new()))
            .lock()
        {
            if let Some(old) = old {
                if old != new_id {
                    metas.remove(&old);
                }
            }
            metas.insert(
                new_id,
                NotificationMeta {
                    app_id,
                    id,
                    actions: action_map,
                },
            );
        }
        Ok(())
    }

    async fn remove_notification(&self, app_id: String, id: String) -> fdo::Result<()> {
        let Some(notification_id) = PORTAL_NOTIFICATIONS
            .get_or_init(|| Mutex::new(HashMap::new()))
            .lock()
            .ok()
            .and_then(|mut ids| ids.remove(&(app_id, id)))
        else {
            return Ok(());
        };
        if let Ok(mut metas) = NOTIFICATION_META
            .get_or_init(|| Mutex::new(HashMap::new()))
            .lock()
        {
            metas.remove(&notification_id);
        }
        let conn = zbus::Connection::session()
            .await
            .map_err(|err| fdo::Error::Failed(err.to_string()))?;
        let _ = conn
            .call_method(
                Some("org.freedesktop.Notifications"),
                "/org/freedesktop/Notifications",
                Some("org.freedesktop.Notifications"),
                "CloseNotification",
                &(notification_id,),
            )
            .await;
        Ok(())
    }

    #[zbus(signal)]
    async fn action_invoked(
        emitter: &SignalEmitter<'_>,
        app_id: &str,
        id: &str,
        action: &str,
        parameter: Vec<OwnedValue>,
    ) -> zbus::Result<()>;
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

    #[zbus(property, name = "version")]
    fn version(&self) -> u32 {
        2
    }

    /// Emitowany przez `spawn_settings_watcher`, gdy zmieni się motyw lub dostępność.
    #[zbus(signal)]
    async fn setting_changed(
        emitter: &SignalEmitter<'_>,
        namespace: &str,
        key: &str,
        value: Value<'_>,
    ) -> zbus::Result<()>;
}
