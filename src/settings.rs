//! Configuración del usuario (`~/.config/kaido/config.toml`) y estado (`~/.local/share/kaido/state.toml`).

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Settings {
    pub ssh: Ssh,
    pub theme: Theme,
    pub keys: Keys,
    pub updates: Updates,
    pub banner: Banner,
    pub ui: Ui,
}

#[derive(Deserialize, Serialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Ui {
    /// Marcos de doble línea; `false` usa línea simple.
    pub double_border: bool,
    /// Kanji delante del título de cada marco.
    pub kanji: bool,
}

impl Default for Ui {
    fn default() -> Self {
        Ui { double_border: true, kanji: true }
    }
}

#[derive(Deserialize, Serialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Banner {
    /// Muestra un haiku arriba; `false` oculta el banner.
    pub haiku: bool,
}

impl Default for Banner {
    fn default() -> Self {
        Banner { haiku: true }
    }
}

#[derive(Deserialize, Serialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Updates {
    /// Consulta la última release en GitHub al arrancar y avisa si hay una nueva.
    pub check: bool,
}

/// Valores posibles de `ssh.launcher`, en el orden del diálogo de ajustes.
pub const LAUNCHERS: [&str; 3] = ["auto", "kitten", "ssh"];

#[derive(Deserialize, Serialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Ssh {
    /// `auto` (kitten ssh dentro de kitty, si existe), `kitten` o `ssh`.
    pub launcher: String,
}

#[derive(Deserialize, Serialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Theme {
    /// Fondo de toda la pantalla ("reset" usa el del terminal).
    pub bg: String,
    pub accent: String,
    pub muted: String,
    pub pinned: String,
    pub readonly: String,
    pub error: String,
    pub selection: String,
    /// Fondo de los campos del formulario.
    pub input: String,
}

#[derive(Deserialize)]
#[serde(default)]
pub struct Keys {
    pub up: String,
    pub down: String,
    pub search: String,
    pub connect: String,
    pub pin: String,
    pub tags: String,
    pub add: String,
    pub edit: String,
    pub delete: String,
    pub sort: String,
    pub theme: String,
    pub settings: String,
    pub help: String,
    pub quit: String,
}

#[derive(Serialize, Deserialize, Default)]
pub struct State {
    #[serde(default)]
    pub last_used: BTreeMap<String, u64>,
    /// Arranques con banner; el haiku mostrado es `haiku::at(haiku_count)`.
    #[serde(default)]
    pub haiku_count: u64,
}

impl Default for Updates {
    fn default() -> Self {
        Updates { check: true }
    }
}

impl Default for Ssh {
    fn default() -> Self {
        Ssh { launcher: "auto".into() }
    }
}

impl Default for Theme {
    /// Kanagawa Wave.
    fn default() -> Self {
        palette("#1f1f28", "#7e9cd8", "#727169", "#e6c384", "#957fb8", "#e46876", "#2d4f67", "#2a2a37")
    }
}

impl Default for Keys {
    fn default() -> Self {
        let k = |s: &str| s.to_string();
        Keys {
            up: k("k"),
            down: k("j"),
            search: k("/"),
            connect: k("enter"),
            pin: k("p"),
            tags: k("t"),
            add: k("a"),
            edit: k("e"),
            delete: k("d"),
            sort: k("s"),
            theme: k("T"),
            settings: k("c"),
            help: k("?"),
            quit: k("q"),
        }
    }
}

fn palette(bg: &str, accent: &str, muted: &str, pinned: &str, readonly: &str, error: &str, selection: &str, input: &str) -> Theme {
    let s = |v: &str| v.to_string();
    Theme {
        bg: s(bg),
        accent: s(accent),
        muted: s(muted),
        pinned: s(pinned),
        readonly: s(readonly),
        error: s(error),
        selection: s(selection),
        input: s(input),
    }
}

/// Temas predefinidos, en el orden del selector.
pub fn presets() -> Vec<(&'static str, Theme)> {
    vec![
        ("Kanagawa", Theme::default()),
        ("Clásico", palette("reset", "cyan", "#6c7086", "yellow", "magenta", "red", "#3b4261", "#313244")),
        ("Catppuccin Mocha", palette("#1e1e2e", "#89b4fa", "#6c7086", "#f9e2af", "#cba6f7", "#f38ba8", "#45475a", "#313244")),
        ("Tokyo Night", palette("#1a1b26", "#7aa2f7", "#565f89", "#e0af68", "#bb9af7", "#f7768e", "#292e42", "#1f2335")),
        ("Gruvbox Dark", palette("#282828", "#83a598", "#928374", "#fabd2f", "#d3869b", "#fb4934", "#504945", "#3c3836")),
        ("Nord", palette("#2e3440", "#88c0d0", "#4c566a", "#ebcb8b", "#b48ead", "#bf616a", "#434c5e", "#3b4252")),
        ("Dracula", palette("#282a36", "#8be9fd", "#6272a4", "#f1fa8c", "#bd93f9", "#ff5555", "#44475a", "#343746")),
        ("Solarized Dark", palette("#002b36", "#268bd2", "#586e75", "#b58900", "#6c71c4", "#dc322f", "#0b4456", "#073642")),
    ]
}

#[derive(Serialize)]
struct ThemeDoc<'a> {
    theme: &'a Theme,
}

/// Lo que guarda el diálogo de ajustes; `[keys]` y el resto del fichero no se tocan.
#[derive(Serialize)]
struct PrefsDoc<'a> {
    ssh: &'a Ssh,
    banner: &'a Banner,
    updates: &'a Updates,
    ui: &'a Ui,
    theme: &'a Theme,
}

/// Guarda el tema en `config.toml` sustituyendo solo la sección `[theme]`.
pub fn save_theme(theme: &Theme) -> io::Result<()> {
    save_sections(&ThemeDoc { theme })
}

/// Guarda lanzador, banner, avisos de versión y tema, sustituyendo solo esas secciones.
pub fn save_prefs(s: &Settings) -> io::Result<()> {
    save_sections(&PrefsDoc { ssh: &s.ssh, banner: &s.banner, updates: &s.updates, ui: &s.ui, theme: &s.theme })
}

fn save_sections(doc: &impl Serialize) -> io::Result<()> {
    let dir = app_dir("XDG_CONFIG_HOME", ".config");
    let path = dir.join("config.toml");
    let text = fs::read_to_string(&path).unwrap_or_default();
    let block = toml::to_string(doc).map_err(io::Error::other)?;
    fs::create_dir_all(&dir)?;
    fs::write(path, replace_sections(&text, &block))
}

/// Quita de `text` las secciones que trae `block` y añade `block` al final.
fn replace_sections(text: &str, block: &str) -> String {
    let headers: Vec<&str> = block.lines().map(str::trim).filter(|l| l.starts_with('[')).collect();
    let mut out = String::new();
    let mut skip = false;
    for line in text.lines() {
        let t = line.trim();
        if t.starts_with('[') {
            skip = headers.contains(&t);
        }
        if !skip {
            out += line;
            out.push('\n');
        }
    }
    let out = out.trim_end();
    if out.is_empty() { block.to_string() } else { format!("{out}\n\n{block}") }
}

pub fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."))
}

/// `KAIDO_CONFIG` permite apuntar a otro fichero, útil para probar sin tocar el tuyo.
pub fn ssh_config_path() -> PathBuf {
    std::env::var_os("KAIDO_CONFIG").map(PathBuf::from).unwrap_or_else(|| home().join(".ssh/config"))
}

fn app_dir(var: &str, fallback: &str) -> PathBuf {
    std::env::var_os(var)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| home().join(fallback))
        .join("kaido")
}

pub fn load_settings() -> Result<Settings, String> {
    let path = app_dir("XDG_CONFIG_HOME", ".config").join("config.toml");
    match fs::read_to_string(&path) {
        Ok(text) => toml::from_str(&text).map_err(|e| format!("config.toml: {e}")),
        Err(_) => Ok(Settings::default()),
    }
}

pub fn load_state() -> State {
    let path = app_dir("XDG_DATA_HOME", ".local/share").join("state.toml");
    fs::read_to_string(path).ok().and_then(|t| toml::from_str(&t).ok()).unwrap_or_default()
}

pub fn save_state(state: &State) -> io::Result<()> {
    let dir = app_dir("XDG_DATA_HOME", ".local/share");
    fs::create_dir_all(&dir)?;
    let text = toml::to_string(state).map_err(io::Error::other)?;
    fs::write(dir.join("state.toml"), text)
}

pub fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_replaces_only_theme_section() {
        let text = "[ssh]\nlauncher = \"kitten\"\n\n[theme]\naccent = \"red\"\n\n[keys]\nup = \"k\"\n";
        let theme = &presets()[2].1;
        let block = toml::to_string(&ThemeDoc { theme }).unwrap();
        let out = replace_sections(text, &block);
        assert!(out.contains("[ssh]\nlauncher = \"kitten\""));
        assert!(out.contains("[keys]\nup = \"k\""));
        assert!(!out.contains("red"));
        let parsed: Settings = toml::from_str(&out).unwrap();
        assert_eq!(&parsed.theme, theme);
    }

    #[test]
    fn prefs_replace_their_sections_and_keep_keys() {
        let mut s = Settings::default();
        s.ssh.launcher = "ssh".into();
        s.banner.haiku = false;
        s.updates.check = false;
        s.ui.kanji = false;
        let block = toml::to_string(&PrefsDoc { ssh: &s.ssh, banner: &s.banner, updates: &s.updates, ui: &s.ui, theme: &s.theme }).unwrap();
        let out = replace_sections("[ssh]\nlauncher = \"kitten\"\n\n[keys]\nup = \"w\"\n", &block);
        let parsed: Settings = toml::from_str(&out).unwrap();
        assert_eq!(parsed.ssh.launcher, "ssh");
        assert!(!parsed.banner.haiku && !parsed.updates.check && !parsed.ui.kanji && parsed.ui.double_border);
        assert_eq!(parsed.keys.up, "w");
        assert_eq!(out.matches("[ssh]").count(), 1);
    }

    #[test]
    fn banner_can_be_disabled() {
        let off: Settings = toml::from_str("[banner]\nhaiku = false").unwrap();
        assert!(!off.banner.haiku);
        assert!(Settings::default().banner.haiku);
    }

    #[test]
    fn save_creates_theme_section_when_missing() {
        let out = replace_sections("", &toml::to_string(&ThemeDoc { theme: &Theme::default() }).unwrap());
        let parsed: Settings = toml::from_str(&out).unwrap();
        assert_eq!(parsed.theme, Theme::default());
    }
}
