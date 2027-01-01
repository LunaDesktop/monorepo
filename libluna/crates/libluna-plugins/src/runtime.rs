//! Sandboxed Lua widget runtime.

use std::cell::Cell;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use mlua::{Lua, Table, Value};
use serde::{Deserialize, Serialize};

use crate::manifest::{valid_relative_path, Manifest, Placement};
use crate::prefs::{apply_style, PluginPrefs, StylePatch, WidgetStyle};
use crate::PluginError;

/// Wall-clock budget for one Lua render/detail call (host calls are excluded).
const LUA_TIME_BUDGET: Duration = Duration::from_secs(2);
/// How often the VM checks the time budget (in Lua instructions).
const LUA_HOOK_INSTRUCTIONS: u32 = 20_000;
/// Maximum size of the Lua entry script in bytes.
const MAX_SCRIPT_BYTES: usize = 512 * 1024;
/// Maximum number of HTTP requests a plugin may issue in a single render.
const MAX_HTTP_REQUESTS_PER_CALL: usize = 8;
/// Maximum size of a JSON string accepted by `luna.json_decode`.
const MAX_JSON_INPUT_BYTES: usize = 2 * 1024 * 1024;

/// One key/value row rendered under the widget body.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct WidgetItem {
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub value: String,
    #[serde(default)]
    pub accent: Option<String>,
    /// Optional icon asset (`assets/img/...png|svg`).
    #[serde(default)]
    pub icon: Option<String>,
}

/// Declarative widget view returned by Lua `render(ctx)`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct WidgetView {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub subtitle: String,
    #[serde(default)]
    pub body: String,
    /// Semantic icon hint (`weather`, `clock`, `calendar`, `terminal`, …).
    #[serde(default)]
    pub icon: String,
    /// Optional image asset (`assets/img/...png|svg`).
    #[serde(default)]
    pub image: Option<String>,
    /// Optional `#rrggbb` accent colour.
    #[serde(default)]
    pub accent: Option<String>,
    /// Optional 0..1 progress bar.
    #[serde(default)]
    pub progress: Option<f32>,
    #[serde(default)]
    pub items: Vec<WidgetItem>,
    /// Error shown in place of the widget (also used by the host on failures).
    #[serde(default)]
    pub error: Option<String>,
}

impl WidgetView {
    pub fn error(message: impl Into<String>) -> Self {
        Self {
            error: Some(truncate(&message.into(), 400)),
            ..Self::default()
        }
    }
}

/// One row in a detail section (e.g. a day in a weather forecast).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct DetailRow {
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub value: String,
    /// Secondary line under the label (condition, precipitation, …).
    #[serde(default)]
    pub detail: String,
    /// Optional icon asset (`assets/img/...png|svg`).
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub accent: Option<String>,
}

/// Titled group of rows in the detail view.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct DetailSection {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub subtitle: String,
    #[serde(default)]
    pub rows: Vec<DetailRow>,
}

/// Full-size content returned by Lua `detail(ctx)` — shown in the plugin window.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct DetailView {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub subtitle: String,
    #[serde(default)]
    pub body: String,
    #[serde(default)]
    pub icon: String,
    #[serde(default)]
    pub image: Option<String>,
    #[serde(default)]
    pub accent: Option<String>,
    #[serde(default)]
    pub progress: Option<f32>,
    #[serde(default)]
    pub items: Vec<WidgetItem>,
    #[serde(default)]
    pub sections: Vec<DetailSection>,
    #[serde(default)]
    pub error: Option<String>,
}

impl DetailView {
    pub fn error(message: impl Into<String>) -> Self {
        Self {
            error: Some(truncate(&message.into(), 400)),
            ..Self::default()
        }
    }

    /// Detail synthesized from a compact widget when a plugin has no `detail()`.
    pub fn from_widget(view: &WidgetView) -> Self {
        Self {
            title: view.title.clone(),
            subtitle: view.subtitle.clone(),
            body: view.body.clone(),
            icon: view.icon.clone(),
            image: view.image.clone(),
            accent: view.accent.clone(),
            progress: view.progress,
            items: view.items.clone(),
            sections: Vec::new(),
            error: view.error.clone(),
        }
    }
}

/// Full detail content ready to paint in the plugin view window.
#[derive(Debug, Clone, PartialEq)]
pub struct RenderedDetail {
    pub plugin_id: String,
    pub name: String,
    pub description: String,
    pub category: String,
    pub dir: PathBuf,
    pub view: DetailView,
    pub style: WidgetStyle,
    /// How often the plugin window should refresh its content.
    pub refresh_secs: u64,
}

/// Widget ready to paint in one placement.
#[derive(Debug, Clone, PartialEq)]
pub struct RenderedWidget {
    pub plugin_id: String,
    pub name: String,
    pub description: String,
    pub category: String,
    /// Plugin directory (used by the host to load `assets/img/...`).
    pub dir: PathBuf,
    pub view: WidgetView,
    /// Effective style (manifest/assets, overridden by user prefs).
    pub style: WidgetStyle,
}

struct CachedRender {
    at: Instant,
    view: WidgetView,
}

struct CachedDetail {
    at: Instant,
    view: DetailView,
}

fn locale_candidates(locale: &str) -> Vec<String> {
    let lowered = locale
        .split(['.', '@'])
        .next()
        .unwrap_or(locale)
        .trim()
        .to_ascii_lowercase();
    if lowered.is_empty() {
        return Vec::new();
    }
    let normalized = lowered.replace('_', "-");
    let base = normalized.split('-').next().unwrap_or("").to_owned();
    let mut out = Vec::new();
    if !base.is_empty() {
        out.push(base.clone());
    }
    if !normalized.is_empty() && normalized != base {
        out.push(normalized);
    }
    if !lowered.is_empty() && !out.contains(&lowered) {
        out.push(lowered);
    }
    out
}

fn flatten_json_strings(
    value: &serde_json::Value,
    prefix: &str,
    out: &mut BTreeMap<String, String>,
) {
    match value {
        serde_json::Value::Object(map) => {
            for (key, child) in map {
                let next = if prefix.is_empty() {
                    key.clone()
                } else {
                    format!("{prefix}.{key}")
                };
                flatten_json_strings(child, &next, out);
            }
        }
        serde_json::Value::String(text) => {
            if !prefix.is_empty() {
                out.insert(prefix.to_owned(), text.clone());
            }
        }
        serde_json::Value::Number(number) => {
            if !prefix.is_empty() {
                out.insert(prefix.to_owned(), number.to_string());
            }
        }
        serde_json::Value::Bool(flag) => {
            if !prefix.is_empty() {
                out.insert(prefix.to_owned(), flag.to_string());
            }
        }
        _ => {}
    }
}

fn read_locale_file(dir: &Path, code: &str) -> Option<BTreeMap<String, String>> {
    for candidate in [
        dir.join("lang").join(format!("{code}.json")),
        dir.join("i18n").join(format!("{code}.json")),
        dir.join(format!("{code}.json")),
    ] {
        let Ok(text) = std::fs::read_to_string(&candidate) else {
            continue;
        };
        let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) else {
            continue;
        };
        let mut flat = BTreeMap::new();
        flatten_json_strings(&value, "", &mut flat);
        if !flat.is_empty() {
            return Some(flat);
        }
    }
    None
}

/// Load plugin translations from `<locale>.json` (or `i18n/<locale>.json`).
///
/// English is always loaded first as a fallback, then the requested locale
/// overrides it. Nested JSON objects are flattened into dotted keys.
pub fn load_plugin_locale(dir: &Path, locale: &str) -> BTreeMap<String, String> {
    let mut merged = BTreeMap::new();
    if let Some(en) = read_locale_file(dir, "en") {
        merged.extend(en);
    }
    for code in locale_candidates(locale) {
        if code == "en" {
            continue;
        }
        if let Some(values) = read_locale_file(dir, &code) {
            merged.extend(values);
        }
    }
    merged
}

fn read_style_patch(dir: &Path, name: &str) -> Option<StylePatch> {
    let path = dir.join("assets").join("style").join(name);
    let text = std::fs::read_to_string(path).ok()?;
    serde_json::from_str::<StylePatch>(&text).ok()
}

fn apply_style_files(dir: &Path, style: &mut WidgetStyle, names: &[&str]) {
    for name in names {
        if let Some(patch) = read_style_patch(dir, name) {
            patch.apply(style);
        }
    }
}

/// Default plugin style: `plugin.json` `style` + `assets/style/widget.json`
/// (or `default.json`).
pub fn load_plugin_default_style(dir: &Path, manifest: &Manifest) -> WidgetStyle {
    let mut style = manifest.style.clone();
    apply_style_files(dir, &mut style, &["default.json", "widget.json"]);
    style
}

/// Style for one placement: defaults + `assets/style/<placement>.json`.
pub fn load_plugin_placement_style(
    dir: &Path,
    manifest: &Manifest,
    placement: Placement,
) -> WidgetStyle {
    let mut style = load_plugin_default_style(dir, manifest);
    let file = format!("{}.json", placement.as_str());
    apply_style_files(dir, &mut style, &[file.as_str()]);
    style
}

fn map_to_lua(lua: &Lua, values: &BTreeMap<String, String>) -> mlua::Result<Table> {
    let table = lua.create_table()?;
    for (key, value) in values {
        table.set(key.as_str(), value.as_str())?;
    }
    Ok(table)
}

/// A loaded plugin: manifest, directory, config and cached render.
pub struct Plugin {
    pub manifest: Manifest,
    pub dir: PathBuf,
    config: serde_json::Value,
    cache: HashMap<(Placement, String), CachedRender>,
    detail_cache: HashMap<String, CachedDetail>,
    /// Legacy plugin-supplied default style (only used to migrate pre-2 prefs).
    legacy_style: WidgetStyle,
    styles: HashMap<Placement, WidgetStyle>,
}

impl Plugin {
    pub fn load(dir: &Path, config_dir: &Path) -> Result<Self, PluginError> {
        let manifest_path = dir.join("plugin.json");
        let text = std::fs::read_to_string(&manifest_path)
            .map_err(|err| PluginError(format!("{}: {err}", manifest_path.display())))?;
        let manifest = Manifest::from_json(&text).map_err(PluginError)?;
        let entry = dir.join(&manifest.entry);
        if !entry.is_file() {
            return Err(PluginError(format!(
                "plugin `{}`: missing entry file `{}`",
                manifest.id, manifest.entry
            )));
        }
        let config_path = config_dir.join(format!("{}.json", manifest.id));
        let config = std::fs::read_to_string(config_path)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_else(|| serde_json::json!({}));
        let styles = manifest
            .placements
            .iter()
            .map(|placement| {
                (
                    *placement,
                    load_plugin_placement_style(dir, &manifest, *placement),
                )
            })
            .collect();
        let legacy_style = load_plugin_default_style(dir, &manifest);
        Ok(Self {
            manifest,
            dir: dir.to_path_buf(),
            config,
            cache: HashMap::new(),
            detail_cache: HashMap::new(),
            legacy_style,
            styles,
        })
    }

    /// Legacy plugin-supplied style used by old prefs snapshots.
    pub fn legacy_style(&self) -> &WidgetStyle {
        &self.legacy_style
    }

    /// Default style for a placement (manifest + `assets/style/*.json`).
    pub fn default_style(&self, placement: Placement) -> WidgetStyle {
        self.styles
            .get(&placement)
            .cloned()
            .unwrap_or_else(|| load_plugin_default_style(&self.dir, &self.manifest))
    }

    /// Render cached view for the desktop if still fresh, otherwise run Lua.
    pub fn render(&mut self, now: Instant, locale: &str) -> WidgetView {
        self.render_for(now, locale, Placement::Desktop)
    }

    /// Render cached view for `placement`/`locale` or execute Lua again.
    pub fn render_for(&mut self, now: Instant, locale: &str, placement: Placement) -> WidgetView {
        let ttl = Duration::from_secs(self.manifest.refresh_secs.max(1));
        let key = (placement, locale.to_owned());
        if let Some(cache) = self.cache.get(&key) {
            if now.saturating_duration_since(cache.at) < ttl {
                return cache.view.clone();
            }
        }
        let view = self.execute(locale, placement);
        self.cache.insert(
            key,
            CachedRender {
                at: now,
                view: view.clone(),
            },
        );
        view
    }

    /// Force a fresh render on the desktop (used by the plugin manager refresh).
    pub fn refresh(&mut self, now: Instant, locale: &str) -> WidgetView {
        self.clear_cache();
        self.render(now, locale)
    }

    /// Force a fresh detail render (used when the plugin window opens).
    pub fn refresh_detail(&mut self, now: Instant, locale: &str) -> DetailView {
        self.detail_cache.remove(locale);
        self.detail_for(now, locale)
    }

    /// Full detail content for the plugin window. Falls back to the compact
    /// widget when the plugin does not define `detail(ctx)`/`details(ctx)`.
    pub fn detail_for(&mut self, now: Instant, locale: &str) -> DetailView {
        let ttl = Duration::from_secs(self.manifest.refresh_secs.max(1));
        if let Some(cache) = self.detail_cache.get(locale) {
            if now.saturating_duration_since(cache.at) < ttl {
                return cache.view.clone();
            }
        }
        let view = match self.execute_detail(locale) {
            Some(Ok(view)) => view,
            Some(Err(err)) => DetailView::error(err.0),
            None => DetailView::from_widget(&self.execute(locale, Placement::Desktop)),
        };
        self.detail_cache.insert(
            locale.to_owned(),
            CachedDetail {
                at: now,
                view: view.clone(),
            },
        );
        view
    }

    pub fn clear_cache(&mut self) {
        self.cache.clear();
        self.detail_cache.clear();
    }

    fn execute(&self, locale: &str, placement: Placement) -> WidgetView {
        match self.execute_inner(locale, placement) {
            Ok(view) => view,
            Err(err) => WidgetView::error(err.0),
        }
    }

    fn execute_inner(&self, locale: &str, placement: Placement) -> Result<WidgetView, PluginError> {
        let (lua, returned) = self.load_lua(locale, placement.as_str())?;
        let render = find_function(&lua, &returned, &["render"])?.ok_or_else(|| {
            PluginError(format!(
                "plugin `{}` must define `function render(ctx)`",
                self.manifest.id
            ))
        })?;
        let ctx = self.build_ctx(&lua, locale, placement.as_str())?;
        let value: Value = render
            .call(ctx)
            .map_err(|err| PluginError(format!("Lua render(): {err}")))?;
        Ok(view_from_lua(value))
    }

    /// Runs Lua `detail(ctx)`/`details(ctx)`; `None` when the plugin has neither.
    fn execute_detail(&self, locale: &str) -> Option<Result<DetailView, PluginError>> {
        let (lua, returned) = match self.load_lua(locale, "detail") {
            Ok(pair) => pair,
            Err(err) => return Some(Err(err)),
        };
        let function = match find_function(&lua, &returned, &["detail", "details"]) {
            Ok(Some(function)) => function,
            Ok(None) => return None,
            Err(err) => return Some(Err(PluginError(err.to_string()))),
        };
        let result = (|| {
            let ctx = self.build_ctx(&lua, locale, "detail")?;
            let value: Value = function
                .call(ctx)
                .map_err(|err| PluginError(format!("Lua detail(): {err}")))?;
            Ok(detail_from_lua(value))
        })();
        Some(result)
    }

    /// Creates the sandboxed Lua state, registers the `luna` API and evaluates
    /// the plugin entry file. `placement` is exposed to Lua (`detail` for the
    /// full-size view).
    fn load_lua(&self, locale: &str, placement: &str) -> Result<(Lua, Value), PluginError> {
        let script = std::fs::read_to_string(self.dir.join(&self.manifest.entry))
            .map_err(|err| PluginError(format!("cannot read {}: {err}", self.manifest.entry)))?;
        if script.len() > MAX_SCRIPT_BYTES {
            return Err(PluginError(format!(
                "entry script is too large ({} bytes > {MAX_SCRIPT_BYTES})",
                script.len()
            )));
        }
        let lua = Lua::new();
        // Bound Lua heap usage so a misbehaving plugin cannot exhaust session RAM.
        let _ = lua.set_memory_limit(16 * 1024 * 1024);
        // Bound Lua CPU time so `while true do end` cannot freeze the shell.
        // Host calls (network) extend the deadline so slow I/O is not counted.
        let deadline = Arc::new(Mutex::new(Instant::now() + LUA_TIME_BUDGET));
        {
            let deadline = deadline.clone();
            let _ = lua.set_hook(
                mlua::HookTriggers::new().every_nth_instruction(LUA_HOOK_INSTRUCTIONS),
                move |_lua, _debug| {
                    let expired = deadline
                        .lock()
                        .map(|deadline| Instant::now() > *deadline)
                        .unwrap_or(false);
                    if expired {
                        Err(mlua::Error::runtime("plugin exceeded the time limit"))
                    } else {
                        Ok(mlua::VmState::Continue)
                    }
                },
            );
        }
        // Sandbox: plugins get only pure Lua libraries and the explicit `luna`
        // API. Filesystem, process spawning and dynamic loading are unavailable.
        {
            let globals = lua.globals();
            for name in [
                "os",
                "io",
                "package",
                "debug",
                "dofile",
                "loadfile",
                "load",
                "require",
                "collectgarbage",
            ] {
                globals
                    .set(name, Value::Nil)
                    .map_err(|err| PluginError(err.to_string()))?;
            }

            let luna = lua
                .create_table()
                .map_err(|err| PluginError(err.to_string()))?;
            let now_unix = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);
            luna.set("now", now_unix)
                .map_err(|err| PluginError(err.to_string()))?;
            luna.set("locale", locale.to_owned())
                .map_err(|err| PluginError(err.to_string()))?;
            luna.set("placement", placement.to_owned())
                .map_err(|err| PluginError(err.to_string()))?;
            let translations = load_plugin_locale(&self.dir, locale);
            let i18n_table =
                map_to_lua(&lua, &translations).map_err(|err| PluginError(err.to_string()))?;
            luna.set("i18n", i18n_table.clone())
                .map_err(|err| PluginError(err.to_string()))?;
            let asset_fn = lua
                .create_function(|_, path: String| -> mlua::Result<String> {
                    Ok(normalize_asset_arg(&path))
                })
                .map_err(|err| PluginError(err.to_string()))?;
            luna.set("asset", asset_fn)
                .map_err(|err| PluginError(err.to_string()))?;
            let decode_deadline = deadline.clone();
            let json_decode = lua
                .create_function(move |lua, text: String| -> mlua::Result<Value> {
                    if text.len() > MAX_JSON_INPUT_BYTES {
                        return Err(mlua::Error::runtime("JSON input is too large"));
                    }
                    let started = Instant::now();
                    let value: serde_json::Value =
                        serde_json::from_str(&text).map_err(mlua::Error::external)?;
                    let converted = json_to_lua(lua, &value);
                    extend_deadline(&decode_deadline, started);
                    converted
                })
                .map_err(|err| PluginError(err.to_string()))?;
            luna.set("json_decode", json_decode)
                .map_err(|err| PluginError(err.to_string()))?;
            if self.manifest.has_permission("system") {
                let system_deadline = deadline.clone();
                let system_fn = lua
                    .create_function(move |lua, _: ()| -> mlua::Result<Value> {
                        let started = Instant::now();
                        let info = crate::system::collect();
                        let value =
                            serde_json::to_value(&info).map_err(mlua::Error::external)?;
                        let converted = json_to_lua(lua, &value);
                        extend_deadline(&system_deadline, started);
                        converted
                    })
                    .map_err(|err| PluginError(err.to_string()))?;
                luna.set("system", system_fn)
                    .map_err(|err| PluginError(err.to_string()))?;
            }
            if self.manifest.has_permission("network") {
                let hosts = self.manifest.network_hosts.clone();
                let http_deadline = deadline.clone();
                let requests = Cell::new(0usize);
                let http_get = lua
                    .create_function(move |_, url: String| -> mlua::Result<String> {
                        let used = requests.get() + 1;
                        if used > MAX_HTTP_REQUESTS_PER_CALL {
                            return Err(mlua::Error::external(format!(
                                "too many network requests (max {MAX_HTTP_REQUESTS_PER_CALL} per render)"
                            )));
                        }
                        requests.set(used);
                        let started = Instant::now();
                        let body =
                            crate::net::fetch_plugin_text(&url, &hosts).map_err(mlua::Error::external);
                        extend_deadline(&http_deadline, started);
                        body
                    })
                    .map_err(|err| PluginError(err.to_string()))?;
                luna.set("http_get", http_get)
                    .map_err(|err| PluginError(err.to_string()))?;
            }
            lua.globals()
                .set("luna", luna)
                .map_err(|err| PluginError(err.to_string()))?;
        }

        let chunk = lua.load(&script).set_name(&self.manifest.entry);
        let returned: Value = chunk
            .eval()
            .map_err(|err| PluginError(format!("Lua: {err}")))?;
        Ok((lua, returned))
    }

    fn build_ctx(&self, lua: &Lua, locale: &str, placement: &str) -> Result<Table, PluginError> {
        let ctx = lua
            .create_table()
            .map_err(|err| PluginError(err.to_string()))?;
        ctx.set("locale", locale.to_owned())
            .map_err(|err| PluginError(err.to_string()))?;
        ctx.set("placement", placement.to_owned())
            .map_err(|err| PluginError(err.to_string()))?;
        ctx.set(
            "now",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0),
        )
        .map_err(|err| PluginError(err.to_string()))?;
        let config = json_to_lua(lua, &self.config).map_err(|err| PluginError(err.to_string()))?;
        ctx.set("config", config)
            .map_err(|err| PluginError(err.to_string()))?;
        // Reuse the `luna.i18n` table loaded in `load_lua` instead of re-reading JSON from disk.
        let i18n_table: Table = lua
            .globals()
            .get::<Table>("luna")
            .and_then(|luna| luna.get::<Table>("i18n"))
            .or_else(|_| {
                let translations = load_plugin_locale(&self.dir, locale);
                map_to_lua(lua, &translations)
            })
            .map_err(|err| PluginError(err.to_string()))?;
        ctx.set("i18n", i18n_table)
            .map_err(|err| PluginError(err.to_string()))?;
        let asset_fn = lua
            .create_function(|_, path: String| -> mlua::Result<String> {
                Ok(normalize_asset_arg(&path))
            })
            .map_err(|err| PluginError(err.to_string()))?;
        ctx.set("asset", asset_fn)
            .map_err(|err| PluginError(err.to_string()))?;
        ctx.set("plugin_id", self.manifest.id.clone())
            .map_err(|err| PluginError(err.to_string()))?;
        Ok(ctx)
    }
}

/// Looks up a Lua function in the module return table first, then in globals.
fn find_function(
    lua: &Lua,
    returned: &Value,
    names: &[&str],
) -> Result<Option<mlua::Function>, PluginError> {
    if let Value::Table(table) = returned {
        for name in names {
            let function: Option<mlua::Function> = table
                .get(*name)
                .map_err(|err| PluginError(err.to_string()))?;
            if function.is_some() {
                return Ok(function);
            }
        }
    }
    let globals = lua.globals();
    for name in names {
        let value: Value = globals
            .get(*name)
            .map_err(|err| PluginError(err.to_string()))?;
        if let Value::Function(function) = value {
            return Ok(Some(function));
        }
    }
    Ok(None)
}

/// Push the Lua deadline forward by the time spent inside a host call.
fn extend_deadline(deadline: &Arc<Mutex<Instant>>, started: Instant) {
    if let Ok(mut deadline) = deadline.lock() {
        *deadline += started.elapsed();
    }
}

fn normalize_asset_arg(path: &str) -> String {
    let mut trimmed = path.trim().replace('\\', "/");
    while trimmed.starts_with("./") {
        trimmed = trimmed[2..].to_owned();
    }
    if trimmed.starts_with("assets/") {
        trimmed
    } else if trimmed.contains('/') {
        format!("assets/{trimmed}")
    } else {
        format!("assets/img/{trimmed}")
    }
}

fn asset_path(table: &Table, key: &str) -> Option<String> {
    let value = table_string(table, key);
    let trimmed = value.trim().replace('\\', "/");
    if trimmed.is_empty() || trimmed.len() > 256 || !valid_relative_path(&trimmed) {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    (lower.ends_with(".png") || lower.ends_with(".svg")).then_some(trimmed)
}

fn json_to_lua(lua: &Lua, value: &serde_json::Value) -> mlua::Result<Value> {
    Ok(match value {
        serde_json::Value::Null => Value::Nil,
        serde_json::Value::Bool(flag) => Value::Boolean(*flag),
        serde_json::Value::Number(number) => {
            if let Some(int) = number.as_i64() {
                Value::Integer(int)
            } else {
                Value::Number(number.as_f64().unwrap_or(0.0))
            }
        }
        serde_json::Value::String(text) => Value::String(lua.create_string(text)?),
        serde_json::Value::Array(items) => {
            let table = lua.create_table()?;
            for (index, item) in items.iter().enumerate() {
                table.set(index + 1, json_to_lua(lua, item)?)?;
            }
            Value::Table(table)
        }
        serde_json::Value::Object(map) => {
            let table = lua.create_table()?;
            for (key, item) in map {
                table.set(key.as_str(), json_to_lua(lua, item)?)?;
            }
            Value::Table(table)
        }
    })
}

fn accent_from(table: &Table) -> Option<String> {
    let value = table_string(table, "accent");
    (!value.is_empty() && valid_hex_color(&value)).then_some(value)
}

fn items_from_lua(table: &Table) -> Vec<WidgetItem> {
    let mut items = Vec::new();
    if let Ok(Value::Table(list)) = table.get::<mlua::Value>("items") {
        let mut index = 1;
        while index <= 16 {
            let Ok(Value::Table(item)) = list.get::<Value>(index) else {
                break;
            };
            let label = table_string(&item, "label");
            let value = table_string(&item, "value");
            let accent = accent_from(&item);
            let icon = asset_path(&item, "icon");
            if !label.is_empty() || !value.is_empty() {
                items.push(WidgetItem {
                    label,
                    value,
                    accent,
                    icon,
                });
            }
            index += 1;
        }
    }
    items
}

fn view_from_lua(value: Value) -> WidgetView {
    let Value::Table(table) = value else {
        return WidgetView::error("render() must return a table");
    };
    let error = table_string(&table, "error");
    WidgetView {
        title: table_string(&table, "title"),
        subtitle: table_string(&table, "subtitle"),
        body: table_string(&table, "body"),
        icon: table_string(&table, "icon"),
        image: asset_path(&table, "image"),
        accent: accent_from(&table),
        progress: table_number(&table, "progress").map(|value| value.clamp(0.0, 1.0) as f32),
        items: items_from_lua(&table),
        error: (!error.is_empty()).then_some(error),
    }
}

fn detail_from_lua(value: Value) -> DetailView {
    let Value::Table(table) = value else {
        return DetailView::error("detail() must return a table");
    };
    let error = table_string(&table, "error");
    let mut sections = Vec::new();
    if let Ok(Value::Table(list)) = table.get::<mlua::Value>("sections") {
        let mut section_index = 1;
        while section_index <= 8 {
            let Ok(Value::Table(section)) = list.get::<Value>(section_index) else {
                break;
            };
            let mut rows = Vec::new();
            if let Ok(Value::Table(list)) = section.get::<mlua::Value>("rows") {
                let mut row_index = 1;
                while row_index <= 64 {
                    let Ok(Value::Table(row)) = list.get::<Value>(row_index) else {
                        break;
                    };
                    let label = table_string(&row, "label");
                    let row_value = table_string(&row, "value");
                    let detail = table_string(&row, "detail");
                    if label.is_empty() && row_value.is_empty() && detail.is_empty() {
                        row_index += 1;
                        continue;
                    }
                    rows.push(DetailRow {
                        label,
                        value: row_value,
                        detail,
                        icon: asset_path(&row, "icon"),
                        accent: accent_from(&row),
                    });
                    row_index += 1;
                }
            }
            let title = table_string(&section, "title");
            let subtitle = table_string(&section, "subtitle");
            if !title.is_empty() || !subtitle.is_empty() || !rows.is_empty() {
                sections.push(DetailSection {
                    title,
                    subtitle,
                    rows,
                });
            }
            section_index += 1;
        }
    }
    DetailView {
        title: table_string(&table, "title"),
        subtitle: table_string(&table, "subtitle"),
        body: table_string(&table, "body"),
        icon: table_string(&table, "icon"),
        image: asset_path(&table, "image"),
        accent: accent_from(&table),
        progress: table_number(&table, "progress").map(|value| value.clamp(0.0, 1.0) as f32),
        items: items_from_lua(&table),
        sections,
        error: (!error.is_empty()).then_some(error),
    }
}

fn table_string(table: &Table, key: &str) -> String {
    let value: Value = table.get(key).unwrap_or(Value::Nil);
    let text = match value {
        Value::String(s) => s.to_str().map(|v| v.to_string()).unwrap_or_default(),
        Value::Integer(n) => n.to_string(),
        Value::Number(n) => n.to_string(),
        Value::Boolean(b) => b.to_string(),
        _ => String::new(),
    };
    truncate(&text, 2048)
}

fn table_number(table: &Table, key: &str) -> Option<f64> {
    match table.get::<Value>(key).ok()? {
        Value::Number(n) => Some(n),
        Value::Integer(n) => Some(n as f64),
        Value::String(s) => s.to_str().ok().and_then(|v| v.parse().ok()),
        _ => None,
    }
}

fn valid_hex_color(value: &str) -> bool {
    value.len() == 7 && value.starts_with('#') && value[1..].chars().all(|c| c.is_ascii_hexdigit())
}

fn truncate(text: &str, limit: usize) -> String {
    if text.chars().count() <= limit {
        return text.to_owned();
    }
    text.chars()
        .take(limit.saturating_sub(1))
        .collect::<String>()
        + "…"
}

/// Loaded plugins and render cache.
pub struct PluginManager {
    plugins_dir: PathBuf,
    config_dir: PathBuf,
    plugins: Vec<Plugin>,
    errors: HashMap<PathBuf, String>,
    prefs: PluginPrefs,
}

impl PluginManager {
    pub fn load(plugins_dir: PathBuf, config_dir: PathBuf) -> Self {
        let prefs = PluginPrefs::load(&config_dir);
        let mut manager = Self {
            plugins_dir,
            config_dir,
            plugins: Vec::new(),
            errors: HashMap::new(),
            prefs,
        };
        manager.reload();
        manager
    }

    pub fn system() -> Self {
        Self::load(
            crate::install::default_plugins_dir(),
            crate::install::default_config_dir(),
        )
    }

    pub fn plugins_dir(&self) -> &Path {
        &self.plugins_dir
    }

    pub fn config_dir(&self) -> &Path {
        &self.config_dir
    }

    pub fn reload(&mut self) {
        self.plugins.clear();
        self.errors.clear();
        let Ok(entries) = std::fs::read_dir(&self.plugins_dir) else {
            return;
        };
        let mut paths: Vec<PathBuf> = entries
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .filter(|path| path.is_dir())
            .collect();
        paths.sort();
        for path in paths {
            if path
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with('.'))
            {
                continue;
            }
            match Plugin::load(&path, &self.config_dir) {
                Ok(plugin) => self.plugins.push(plugin),
                Err(err) => {
                    self.errors.insert(path, err.to_string());
                }
            }
        }
    }

    pub fn plugins(&self) -> &[Plugin] {
        &self.plugins
    }

    pub fn plugin(&self, id: &str) -> Option<&Plugin> {
        self.plugins.iter().find(|plugin| plugin.manifest.id == id)
    }

    pub fn plugin_mut(&mut self, id: &str) -> Option<&mut Plugin> {
        self.plugins
            .iter_mut()
            .find(|plugin| plugin.manifest.id == id)
    }

    pub fn errors(&self) -> &HashMap<PathBuf, String> {
        &self.errors
    }

    /// Render widgets registered for `placement` at the current time.
    pub fn render(&mut self, placement: Placement, locale: &str) -> Vec<RenderedWidget> {
        self.render_at(placement, locale, Instant::now())
    }

    pub fn render_at(
        &mut self,
        placement: Placement,
        locale: &str,
        now: Instant,
    ) -> Vec<RenderedWidget> {
        let mut out = Vec::new();
        for plugin in &mut self.plugins {
            if !plugin.manifest.placements.contains(&placement) {
                continue;
            }
            let pref = self.prefs.preference(&plugin.manifest.id);
            if !pref.allows_placement(placement, &plugin.manifest.placements) {
                continue;
            }
            let placement_default = WidgetStyle::system_default(placement);
            let style = pref.style_for(&placement_default, plugin.legacy_style());
            let mut view = plugin.render_for(now, locale, placement);
            apply_style(&mut view, &style);
            out.push(RenderedWidget {
                plugin_id: plugin.manifest.id.clone(),
                name: plugin.manifest.display_name(locale),
                description: plugin.manifest.display_description(locale),
                category: plugin.manifest.category_label(locale),
                dir: plugin.dir.clone(),
                view,
                style,
            });
        }
        out
    }

    /// Full detail content for plugin `id` (used by `luna-plugin-view`).
    pub fn render_detail(&mut self, id: &str, locale: &str) -> Option<RenderedDetail> {
        self.render_detail_at(id, locale, Instant::now(), false)
    }

    /// Full detail content, optionally forcing a fresh Lua call (skip cache).
    pub fn render_detail_at(
        &mut self,
        id: &str,
        locale: &str,
        now: Instant,
        fresh: bool,
    ) -> Option<RenderedDetail> {
        let index = self
            .plugins
            .iter()
            .position(|plugin| plugin.manifest.id == id)?;
        let pref = self.prefs.preference(id);
        let placement_default = WidgetStyle::system_default(Placement::Desktop);
        let plugin = &mut self.plugins[index];
        let style = pref.style_for(&placement_default, plugin.legacy_style());
        let mut view = if fresh {
            plugin.refresh_detail(now, locale)
        } else {
            plugin.detail_for(now, locale)
        };
        crate::prefs::apply_detail_style(&mut view, &style);
        Some(RenderedDetail {
            plugin_id: plugin.manifest.id.clone(),
            name: plugin.manifest.display_name(locale),
            description: plugin.manifest.display_description(locale),
            category: plugin.manifest.category_label(locale),
            dir: plugin.dir.clone(),
            view,
            style,
            refresh_secs: plugin.manifest.refresh_secs,
        })
    }

    /// Force a fresh detail render for plugin `id`.
    pub fn refresh_detail(&mut self, id: &str, locale: &str) -> Option<RenderedDetail> {
        self.render_detail_at(id, locale, Instant::now(), true)
    }

    /// Current user display/style preferences.
    pub fn prefs(&self) -> &PluginPrefs {
        &self.prefs
    }

    /// Mutable preferences (call [`PluginManager::save_prefs`] afterwards).
    pub fn prefs_mut(&mut self) -> &mut PluginPrefs {
        &mut self.prefs
    }

    /// Save preferences to `prefs.json` in the config directory.
    pub fn save_prefs(&self) -> Result<(), PluginError> {
        self.prefs.save(&self.config_dir)
    }

    /// Reload preferences from disk (e.g. after editing them in Settings).
    pub fn reload_prefs(&mut self) {
        self.prefs = PluginPrefs::load(&self.config_dir);
    }

    /// Clear every render cache (e.g. after installing/removing a plugin).
    pub fn refresh(&mut self) {
        self.reload();
        self.reload_prefs();
    }

    /// Plugins that currently have a launcher pseudo-app enabled.
    pub fn pseudo_app_plugins(&self) -> Vec<&Plugin> {
        self.plugins
            .iter()
            .filter(|plugin| crate::pseudo_app::pseudo_app_enabled(&plugin.manifest, &self.prefs))
            .collect()
    }

    /// Synchronizes launcher pseudo-app entries in `apps_dir`.
    pub fn sync_pseudo_apps_in(&self, apps_dir: &Path) -> Result<usize, PluginError> {
        let manifests: Vec<&Manifest> =
            self.plugins.iter().map(|plugin| &plugin.manifest).collect();
        crate::pseudo_app::sync_pseudo_apps_in(&manifests, &self.prefs, apps_dir)
    }

    /// Synchronizes launcher pseudo-app entries in `$XDG_DATA_HOME/applications`.
    pub fn sync_pseudo_apps(&self) -> Result<usize, PluginError> {
        let manifests: Vec<&Manifest> =
            self.plugins.iter().map(|plugin| &plugin.manifest).collect();
        crate::pseudo_app::sync_pseudo_apps(&manifests, &self.prefs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::PLUGIN_API;

    fn temp_dir(label: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "libluna-plugins-{label}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&path).unwrap();
        path
    }

    fn write_plugin(
        root: &Path,
        id: &str,
        placements: &[&str],
        script: &str,
        config: Option<&str>,
    ) {
        let dir = root.join(id);
        std::fs::create_dir_all(&dir).unwrap();
        let placements_json = placements
            .iter()
            .map(|p| format!("\"{p}\""))
            .collect::<Vec<_>>()
            .join(",");
        std::fs::write(
            dir.join("plugin.json"),
            format!(
                r#"{{"id":"{id}","name":"Test {id}","version":"1.0.0","description":"test","category":"Widgets","placements":[{placements_json}],"refresh_secs":60,"api":{PLUGIN_API},"i18n":{{"pl":{{"name":"Test PL"}}}}}}"#
            ),
        )
        .unwrap();
        std::fs::write(dir.join("main.lua"), script).unwrap();
        if let Some(config) = config {
            let cfg_dir = root.join("../cfg");
            std::fs::create_dir_all(&cfg_dir).unwrap();
            std::fs::write(cfg_dir.join(format!("{id}.json")), config).unwrap();
        }
    }

    #[test]
    fn renders_widget_and_respects_placements() {
        let root = temp_dir("render");
        let config = temp_dir("render-cfg");
        write_plugin(
            &root,
            "weather",
            &["desktop", "popup-calendar"],
            r##"
            function render(ctx)
                return {
                    title = "Weather",
                    subtitle = ctx.locale,
                    icon = "weather",
                    accent = "#4aa3ff",
                    progress = 0.5,
                    items = {
                        { label = "City", value = ctx.config.city or "?" },
                    },
                }
            end
            "##,
            None,
        );
        std::fs::write(config.join("weather.json"), r#"{"city":"Warszawa"}"#).unwrap();
        let mut manager = PluginManager::load(root.clone(), config);
        let view = manager.render_at(Placement::Desktop, "pl_PL", Instant::now());
        assert_eq!(view.len(), 1);
        assert_eq!(view[0].name, "Test PL");
        assert_eq!(view[0].view.title, "Weather");
        assert_eq!(view[0].view.subtitle, "pl_PL");
        assert_eq!(view[0].view.items[0].value, "Warszawa");
        assert!(manager
            .render_at(Placement::Panel, "pl", Instant::now())
            .is_empty());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn sandbox_hides_os_and_io() {
        let root = temp_dir("sandbox");
        let config = temp_dir("sandbox-cfg");
        write_plugin(
            &root,
            "safe",
            &["desktop"],
            r##"
            function render(ctx)
                return { title = tostring(os) .. "/" .. tostring(io) }
            end
            "##,
            None,
        );
        let mut manager = PluginManager::load(root.clone(), config);
        let widgets = manager.render_at(Placement::Desktop, "en", Instant::now());
        assert_eq!(widgets[0].view.title, "nil/nil");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn system_metrics_are_gated_by_permission() {
        let root = temp_dir("system");
        let config = temp_dir("system-cfg");
        write_plugin(
            &root,
            "nosys",
            &["desktop"],
            r##"function render(ctx) return { title = tostring(luna.system) } end"##,
            None,
        );
        let dir = root.join("withsys");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("plugin.json"),
            format!(
                r#"{{"id":"withsys","name":"Sys","version":"1.0.0","placements":["desktop"],"permissions":["system"],"api":{PLUGIN_API}}}"#
            ),
        )
        .unwrap();
        std::fs::write(
            dir.join("main.lua"),
            r##"function render(ctx)
                local info = luna.system()
                return { title = tostring(info.memory.total_bytes), body = tostring(info.cpu.cores) }
            end"##,
        )
        .unwrap();
        let mut manager = PluginManager::load(root.clone(), config);
        let widgets = manager.render_at(Placement::Desktop, "en", Instant::now());
        let nosys = widgets.iter().find(|w| w.plugin_id == "nosys").unwrap();
        assert_eq!(nosys.view.title, "nil");
        let withsys = widgets.iter().find(|w| w.plugin_id == "withsys").unwrap();
        assert!(withsys.view.error.is_none(), "{:?}", withsys.view.error);
        assert!(withsys.view.title.parse::<u64>().unwrap_or(0) > 0);
        assert!(withsys.view.body.parse::<u32>().unwrap_or(0) >= 1);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn infinite_loop_is_stopped_by_time_budget() {
        let root = temp_dir("loop");
        let config = temp_dir("loop-cfg");
        write_plugin(
            &root,
            "loop",
            &["desktop"],
            r##"function render(ctx) while true do end end"##,
            None,
        );
        let mut manager = PluginManager::load(root.clone(), config);
        let started = Instant::now();
        let widgets = manager.render_at(Placement::Desktop, "en", Instant::now());
        assert!(started.elapsed() < Duration::from_secs(10));
        assert!(widgets[0]
            .view
            .error
            .as_deref()
            .unwrap_or("")
            .contains("time limit"));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn errors_are_reported_not_panicked() {
        let root = temp_dir("error");
        let config = temp_dir("error-cfg");
        write_plugin(
            &root,
            "broken",
            &["desktop"],
            r##"function render(ctx) error("boom") end"##,
            None,
        );
        let mut manager = PluginManager::load(root.clone(), config);
        let widgets = manager.render_at(Placement::Desktop, "en", Instant::now());
        assert!(widgets[0]
            .view
            .error
            .as_deref()
            .unwrap_or("")
            .contains("boom"));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn caches_until_refresh_interval() {
        let root = temp_dir("cache");
        let config = temp_dir("cache-cfg");
        write_plugin(
            &root,
            "counter",
            &["desktop"],
            r##"
            calls = (calls or 0) + 1
            function render(ctx) return { title = tostring(calls) } end
            "##,
            None,
        );
        let mut manager = PluginManager::load(root.clone(), config);
        let t0 = Instant::now();
        assert_eq!(
            manager.render_at(Placement::Desktop, "en", t0)[0]
                .view
                .title,
            "1"
        );
        assert_eq!(
            manager.render_at(Placement::Desktop, "en", t0 + Duration::from_secs(10))[0]
                .view
                .title,
            "1"
        );
        assert_eq!(
            manager.render_at(Placement::Desktop, "en", t0 + Duration::from_secs(61))[0]
                .view
                .title,
            "1"
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn uses_translation_json_files() {
        let root = temp_dir("i18n");
        let config = temp_dir("i18n-cfg");
        write_plugin(
            &root,
            "i18nplug",
            &["desktop"],
            r##"
            function render(ctx)
                local t = ctx.i18n or {}
                return { title = t.title or "?", subtitle = t["nested.value"] or "missing", body = luna.i18n.title or "?" }
            end
            "##,
            None,
        );
        std::fs::write(
            root.join("i18nplug/en.json"),
            r#"{"title":"Weather","nested":{"value":"English fallback"}}"#,
        )
        .unwrap();
        std::fs::write(root.join("i18nplug/pl.json"), r#"{"title":"Pogoda"}"#).unwrap();
        let mut manager = PluginManager::load(root.clone(), config);
        let pl = manager.render_at(Placement::Desktop, "pl_PL.UTF-8", Instant::now());
        assert_eq!(pl[0].view.title, "Pogoda");
        assert_eq!(pl[0].view.subtitle, "English fallback");
        assert_eq!(pl[0].view.body, "Pogoda");
        manager.plugin_mut("i18nplug").unwrap().clear_cache();
        let de = manager.render_at(Placement::Desktop, "de", Instant::now());
        assert_eq!(de[0].view.title, "Weather");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn prefs_filter_placements_and_apply_style() {
        let root = temp_dir("prefs");
        let config = temp_dir("prefs-cfg");
        write_plugin(
            &root,
            "styled",
            &["desktop", "popup-settings"],
            r##"
            function render(ctx)
                return {
                    title = "Weather",
                    subtitle = "Warszawa",
                    body = "Clear",
                    accent = "#4aa3ff",
                    progress = 0.5,
                    items = { { label = "Humidity", value = "50%" } },
                }
            end
            "##,
            None,
        );
        std::fs::write(
            config.join("prefs.json"),
            r##"{
                "version": 1,
                "plugins": {
                    "styled": {
                        "enabled": true,
                        "placements": ["popup-settings"],
                        "style": {
                            "accent": "#112233",
                            "compact": true,
                            "show_subtitle": false,
                            "show_items": false
                        }
                    }
                }
            }"##,
        )
        .unwrap();
        let mut manager = PluginManager::load(root.clone(), config.clone());
        assert!(manager
            .render_at(Placement::Desktop, "en", Instant::now())
            .is_empty());
        let widgets = manager.render_at(Placement::PopupSettings, "en", Instant::now());
        assert_eq!(widgets.len(), 1);
        let widget = &widgets[0];
        assert_eq!(widget.view.title, "Weather");
        assert_eq!(widget.view.subtitle, "");
        assert_eq!(widget.view.body, "Clear");
        assert_eq!(widget.view.accent.as_deref(), Some("#112233"));
        assert!(widget.view.items.is_empty());
        assert!(widget.style.compact);

        manager.prefs_mut().set_enabled("styled", false);
        assert!(manager
            .render_at(Placement::PopupSettings, "en", Instant::now())
            .is_empty());
        let _ = std::fs::remove_dir_all(root);
        let _ = std::fs::remove_dir_all(config);
    }

    #[test]
    fn loads_lang_dir_style_assets_and_image_icons() {
        let root = temp_dir("assets");
        let config = temp_dir("assets-cfg");
        let dir = root.join("assetsplug");
        std::fs::create_dir_all(dir.join("lang")).unwrap();
        std::fs::create_dir_all(dir.join("assets/img")).unwrap();
        std::fs::create_dir_all(dir.join("assets/style")).unwrap();
        std::fs::write(
            dir.join("plugin.json"),
            format!(
                r##"{{"id":"assetsplug","name":"Assets","version":"1.0.0","placements":["desktop","popup-settings"],"api":{PLUGIN_API}}}"##
            ),
        )
        .unwrap();
        std::fs::write(dir.join("lang/en.json"), r#"{"title":"Hello"}"#).unwrap();
        std::fs::write(
            dir.join("assets/style/widget.json"),
            r##"{"accent":"#123456","compact":true}"##,
        )
        .unwrap();
        std::fs::write(
            dir.join("assets/style/popup-settings.json"),
            r##"{"compact":false,"show_subtitle":false}"##,
        )
        .unwrap();
        std::fs::write(
            dir.join("main.lua"),
            r##"function render(ctx)
                return {
                    title = (ctx.i18n or {}).title or "?",
                    subtitle = "Sub",
                    image = luna.asset("img/sun.svg"),
                    items = { { label = "A", value = "1", icon = ctx.asset("img/drop.svg") } },
                }
            end"##,
        )
        .unwrap();
        let mut manager = PluginManager::load(root.clone(), config);
        let desktop = manager.render_at(Placement::Desktop, "en", Instant::now());
        assert_eq!(desktop.len(), 1);
        assert_eq!(desktop[0].view.title, "Hello");
        assert_eq!(desktop[0].view.image.as_deref(), Some("assets/img/sun.svg"));
        assert_eq!(
            desktop[0].view.items[0].icon.as_deref(),
            Some("assets/img/drop.svg")
        );
        // libLuna owns the visual style: desktop is a full card, popups compact.
        assert_eq!(desktop[0].style.accent, "");
        assert!(!desktop[0].style.compact);
        assert_eq!(
            manager.plugin("assetsplug").unwrap().legacy_style().accent,
            "#123456"
        );
        manager.prefs_mut().set_placement(
            "assetsplug",
            Placement::PopupSettings,
            &[Placement::Desktop, Placement::PopupSettings],
            true,
        );
        let popup = manager.render_at(Placement::PopupSettings, "en", Instant::now());
        assert_eq!(popup[0].view.title, "Hello");
        assert_eq!(popup[0].view.subtitle, "Sub");
        assert!(popup[0].style.compact);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn placement_is_exposed_to_lua_and_style_follows_placement() {
        let root = temp_dir("placement");
        let config = temp_dir("placement-cfg");
        let dir = root.join("placed");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("plugin.json"),
            format!(
                r##"{{"id":"placed","name":"Placed","version":"1.0.0","description":"test","category":"Widgets","placements":["desktop","popup-settings"],"refresh_secs":60,"api":{PLUGIN_API},"style":{{"accent":"#abcdef","compact":true}}}}"##
            ),
        )
        .unwrap();
        std::fs::write(
            dir.join("main.lua"),
            r##"function render(ctx) return { title = ctx.placement or "?", subtitle = luna.placement or "?" } end"##,
        )
        .unwrap();
        let mut manager = PluginManager::load(root.clone(), config);
        manager.prefs_mut().set_placement(
            "placed",
            Placement::PopupSettings,
            &[Placement::Desktop, Placement::PopupSettings],
            true,
        );
        let now = Instant::now();
        let desktop = manager.render_at(Placement::Desktop, "en", now);
        let popup = manager.render_at(Placement::PopupSettings, "en", now);
        assert_eq!(desktop[0].view.title, "desktop");
        assert_eq!(desktop[0].view.subtitle, "desktop");
        assert_eq!(popup[0].view.title, "popup-settings");
        assert_eq!(popup[0].view.subtitle, "popup-settings");
        // Old plugin `style` blocks no longer decide the widget look.
        assert_eq!(desktop[0].view.accent, None);
        assert!(!desktop[0].style.compact);
        assert!(popup[0].style.compact);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn detail_uses_lua_sections_json_decode_and_placement() {
        let root = temp_dir("detail");
        let config = temp_dir("detail-cfg");
        write_plugin(
            &root,
            "detailplug",
            &["desktop"],
            r##"
            local data = luna.json_decode('{"daily":{"time":["2026-12-27"],"max":[5.5]}}')
            function render(ctx) return { title = "Weather" } end
            function detail(ctx)
                local rows = {}
                for index, date in ipairs(data.daily.time) do
                    rows[index] = {
                        label = date,
                        value = tostring(data.daily.max[index]),
                        detail = ctx.placement,
                        icon = ctx.asset("img/sun.svg"),
                    }
                end
                return {
                    title = "Weather",
                    subtitle = "Warszawa",
                    body = "6°C · Clear",
                    icon = "weather",
                    image = luna.asset("img/sun.svg"),
                    items = { { label = "Wind", value = "10 km/h", icon = ctx.asset("img/wind.svg") } },
                    sections = { { title = "7-day forecast", subtitle = "Warszawa", rows = rows } },
                }
            end
            "##,
            None,
        );
        let mut manager = PluginManager::load(root.clone(), config);
        let now = Instant::now();
        let detail = manager
            .render_detail_at("detailplug", "pl", now, true)
            .expect("detail rendered");
        assert_eq!(detail.plugin_id, "detailplug");
        assert_eq!(detail.view.title, "Weather");
        assert_eq!(detail.view.image.as_deref(), Some("assets/img/sun.svg"));
        assert_eq!(detail.view.items.len(), 1);
        assert_eq!(detail.view.sections.len(), 1);
        let row = &detail.view.sections[0].rows[0];
        assert_eq!(row.label, "2026-12-27");
        assert_eq!(row.value, "5.5");
        assert_eq!(row.detail, "detail");
        assert_eq!(row.icon.as_deref(), Some("assets/img/sun.svg"));
        assert_eq!(detail.refresh_secs, 60);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn detail_falls_back_to_widget_content() {
        let root = temp_dir("detail-fallback");
        let config = temp_dir("detail-fallback-cfg");
        write_plugin(
            &root,
            "node",
            &["desktop"],
            r##"
            function render(ctx)
                return {
                    title = "Note",
                    subtitle = "Plain",
                    body = "Body",
                    items = { { label = "A", value = "1" } },
                }
            end
            "##,
            None,
        );
        let mut manager = PluginManager::load(root.clone(), config);
        let detail = manager
            .render_detail_at("node", "en", Instant::now(), true)
            .expect("fallback detail");
        assert_eq!(detail.view.title, "Note");
        assert_eq!(detail.view.body, "Body");
        assert_eq!(detail.view.items[0].value, "1");
        assert!(detail.view.sections.is_empty());
        assert!(manager
            .render_detail_at("missing", "en", Instant::now(), true)
            .is_none());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn reloading_prefs_applies_style_overrides_live() {
        let root = temp_dir("live-style");
        let config = temp_dir("live-style-cfg");
        write_plugin(
            &root,
            "live",
            &["desktop"],
            r##"
            function render(ctx)
                return {
                    title = "Title",
                    subtitle = "Sub",
                    body = "Body",
                    items = { { label = "A", value = "1" } },
                }
            end
            "##,
            None,
        );
        let mut manager = PluginManager::load(root.clone(), config.clone());
        let now = Instant::now();
        let before = manager.render_at(Placement::Desktop, "en", now);
        assert_eq!(before[0].view.title, "Title");
        assert!(!before[0].style.compact);

        std::fs::write(
            config.join("prefs.json"),
            r##"{
                "version": 1,
                "plugins": {
                    "live": {
                        "enabled": true,
                        "placements": ["desktop"],
                        "style": {"version": 2, "compact": true, "show_title": false}
                    }
                }
            }"##,
        )
        .unwrap();
        manager.reload_prefs();
        let after = manager.render_at(Placement::Desktop, "en", now);
        assert!(after[0].style.compact);
        assert_eq!(after[0].view.title, "");
        assert_eq!(after[0].view.subtitle, "Sub");

        std::fs::write(
            config.join("prefs.json"),
            r##"{
                "version": 1,
                "plugins": {
                    "live": {
                        "style": {"version": 2, "show_items": false}
                    }
                }
            }"##,
        )
        .unwrap();
        manager.reload_prefs();
        let restored = manager.render_at(Placement::Desktop, "en", now);
        assert_eq!(restored[0].view.title, "Title");
        assert!(!restored[0].style.compact);
        assert!(restored[0].view.items.is_empty());
        let _ = std::fs::remove_dir_all(root);
        let _ = std::fs::remove_dir_all(config);
    }
}
