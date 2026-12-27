//! Sandboxed Lua widget runtime.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use mlua::{Lua, Table, Value};
use serde::{Deserialize, Serialize};

use crate::manifest::{Manifest, Placement};
use crate::prefs::{apply_style, PluginPrefs, WidgetStyle};
use crate::PluginError;

/// One key/value row rendered under the widget body.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct WidgetItem {
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub value: String,
    #[serde(default)]
    pub accent: Option<String>,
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

/// Widget ready to paint in one placement.
#[derive(Debug, Clone, PartialEq)]
pub struct RenderedWidget {
    pub plugin_id: String,
    pub name: String,
    pub description: String,
    pub category: String,
    pub view: WidgetView,
    /// User style overrides (compact mode, accent, hidden sections).
    pub style: WidgetStyle,
}

struct CachedRender {
    at: Instant,
    view: WidgetView,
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
        dir.join(format!("{code}.json")),
        dir.join("i18n").join(format!("{code}.json")),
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
    cache: Option<CachedRender>,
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
        Ok(Self {
            manifest,
            dir: dir.to_path_buf(),
            config,
            cache: None,
        })
    }

    /// Render cached view if still fresh, otherwise execute Lua again.
    pub fn render(&mut self, now: Instant, locale: &str) -> WidgetView {
        let ttl = Duration::from_secs(self.manifest.refresh_secs.max(1));
        if let Some(cache) = &self.cache {
            if now.saturating_duration_since(cache.at) < ttl {
                return cache.view.clone();
            }
        }
        let view = self.execute(locale);
        self.cache = Some(CachedRender {
            at: now,
            view: view.clone(),
        });
        view
    }

    /// Force a fresh render (used by the plugin manager refresh).
    pub fn refresh(&mut self, now: Instant, locale: &str) -> WidgetView {
        self.cache = None;
        self.render(now, locale)
    }

    pub fn clear_cache(&mut self) {
        self.cache = None;
    }

    fn execute(&self, locale: &str) -> WidgetView {
        match self.execute_inner(locale) {
            Ok(view) => view,
            Err(err) => WidgetView::error(err.0),
        }
    }

    fn execute_inner(&self, locale: &str) -> Result<WidgetView, PluginError> {
        let script = std::fs::read_to_string(self.dir.join(&self.manifest.entry))
            .map_err(|err| PluginError(format!("cannot read {}: {err}", self.manifest.entry)))?;
        let lua = Lua::new();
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
            let translations = load_plugin_locale(&self.dir, locale);
            let i18n_table =
                map_to_lua(&lua, &translations).map_err(|err| PluginError(err.to_string()))?;
            luna.set("i18n", i18n_table.clone())
                .map_err(|err| PluginError(err.to_string()))?;
            if self.manifest.has_permission("network") {
                let http_get = lua
                    .create_function(|_, url: String| -> mlua::Result<String> {
                        crate::net::fetch_text(&url).map_err(mlua::Error::external)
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
        let mut render = match &returned {
            Value::Table(table) => table
                .get::<Option<mlua::Function>>("render")
                .map_err(|err| PluginError(err.to_string()))?,
            _ => None,
        };
        if render.is_none() {
            let global: Value = lua
                .globals()
                .get("render")
                .map_err(|err| PluginError(err.to_string()))?;
            if let Value::Function(function) = global {
                render = Some(function);
            }
        }
        let render = render.ok_or_else(|| {
            PluginError(format!(
                "plugin `{}` must define `function render(ctx)`",
                self.manifest.id
            ))
        })?;

        let ctx = lua
            .create_table()
            .map_err(|err| PluginError(err.to_string()))?;
        ctx.set("locale", locale.to_owned())
            .map_err(|err| PluginError(err.to_string()))?;
        ctx.set(
            "now",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0),
        )
        .map_err(|err| PluginError(err.to_string()))?;
        let config = json_to_lua(&lua, &self.config).map_err(|err| PluginError(err.to_string()))?;
        ctx.set("config", config)
            .map_err(|err| PluginError(err.to_string()))?;
        let translations = load_plugin_locale(&self.dir, locale);
        let i18n_table =
            map_to_lua(&lua, &translations).map_err(|err| PluginError(err.to_string()))?;
        ctx.set("i18n", i18n_table)
            .map_err(|err| PluginError(err.to_string()))?;
        ctx.set("plugin_id", self.manifest.id.clone())
            .map_err(|err| PluginError(err.to_string()))?;

        let value: Value = render
            .call(ctx)
            .map_err(|err| PluginError(format!("Lua render(): {err}")))?;
        Ok(view_from_lua(value))
    }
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

fn view_from_lua(value: Value) -> WidgetView {
    let Value::Table(table) = value else {
        return WidgetView::error("render() must return a table");
    };
    let mut view = WidgetView {
        title: table_string(&table, "title"),
        subtitle: table_string(&table, "subtitle"),
        body: table_string(&table, "body"),
        icon: table_string(&table, "icon"),
        accent: {
            let value = table_string(&table, "accent");
            (!value.is_empty() && valid_hex_color(&value)).then_some(value)
        },
        progress: table_number(&table, "progress").map(|value| value.clamp(0.0, 1.0) as f32),
        items: Vec::new(),
        error: {
            let value = table_string(&table, "error");
            (!value.is_empty()).then_some(value)
        },
    };
    if let Ok(Value::Table(items)) = table.get::<mlua::Value>("items") {
        let mut index = 1;
        while index <= 16 {
            let Ok(Value::Table(item)) = items.get::<Value>(index) else {
                break;
            };
            let label = table_string(&item, "label");
            let value = table_string(&item, "value");
            let accent = {
                let value = table_string(&item, "accent");
                (!value.is_empty() && valid_hex_color(&value)).then_some(value)
            };
            if !label.is_empty() || !value.is_empty() {
                view.items.push(WidgetItem {
                    label,
                    value,
                    accent,
                });
            }
            index += 1;
        }
    }
    view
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
            let mut view = plugin.render(now, locale);
            apply_style(&mut view, &pref.style);
            out.push(RenderedWidget {
                plugin_id: plugin.manifest.id.clone(),
                name: plugin.manifest.display_name(locale),
                description: plugin.manifest.display_description(locale),
                category: plugin.manifest.category_label(locale),
                view,
                style: pref.style,
            });
        }
        out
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
}
