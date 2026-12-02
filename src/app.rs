//! Estado de la TUI y comandos de teclado. No dibuja nada: eso es `ui.rs`.

use std::io;
use std::path::Path;

use crossterm::event::KeyCode;

use crate::config::{self, Fields, HostEntry};
use crate::settings::{self, Banner, Settings, Ssh, State, Theme, Ui, Updates};
use crate::store::{self, Store};

pub const LABELS: [&str; 6] = ["Alias", "HostName", "Usuario", "Puerto", "IdentityFile", "Etiquetas"];
/// Placeholder de IdentityFile en "Nuevo host"; si se deja vacío, es lo que se guarda.
pub const DEFAULT_IDENTITY: &str = "~/.ssh/id_rsa";
const ALIAS: usize = 0;
const HOSTNAME: usize = 1;
const USER: usize = 2;
const PORT: usize = 3;
pub const IDENTITY: usize = 4;
pub const TAGS: usize = 5;

#[derive(Clone, Default)]
pub struct Form {
    /// Índice en `store.hosts` del host editado; `None` si es nuevo.
    pub editing: Option<usize>,
    pub values: [String; 6],
    pub focus: usize,
    /// Posición del cursor en caracteres dentro del campo `focus`.
    pub cursor: usize,
    pub error: Option<String>,
}

/// Opción siguiente (`delta` = 1) o anterior (-1) a `cur`, dando la vuelta; si `cur` no está, la primera.
fn cycle<T: PartialEq + Clone>(opts: &[T], cur: &T, delta: isize) -> T {
    let n = opts.len() as isize;
    let next = opts.iter().position(|o| o == cur).map_or(0, |i| (i as isize + delta).rem_euclid(n));
    opts[next as usize].clone()
}

/// Byte donde empieza el carácter `ci` (o el final de la cadena).
fn byte_at(s: &str, ci: usize) -> usize {
    s.char_indices().nth(ci).map_or(s.len(), |(b, _)| b)
}

/// Mueve el foco a `next` y deja el cursor al final de ese campo.
fn set_focus(f: &mut Form, next: usize) {
    f.focus = next;
    f.cursor = f.values[next].chars().count();
}

pub enum Mode {
    Normal,
    Search,
    Form(Form),
    /// Índice en `store.hosts` del host a borrar.
    Confirm(usize),
    /// Versión nueva disponible: ¿actualizar ahora?
    UpdateAsk(String),
    /// Selector de tema: `index` en `settings::presets()` y el tema que había al abrirlo.
    ThemePick { index: usize, original: Theme },
    /// Diálogo de ajustes: fila activa y los valores que había al abrirlo (Esc los restaura).
    Settings { row: usize, original: Box<Prefs> },
    /// Lista de todos los atajos; cualquier tecla la cierra.
    Help,
}

/// Ajustes que se cambian desde el diálogo, más el haiku que se veía.
#[derive(Clone)]
pub struct Prefs {
    ssh: Ssh,
    banner: Banner,
    updates: Updates,
    ui: Ui,
    theme: Theme,
    haiku: Option<u64>,
}

/// Filas del diálogo de ajustes, en orden.
pub const SETTING_LABELS: [&str; 6] =
    ["Lanzador SSH", "Tema", "Haiku en el banner", "Avisar de nuevas versiones", "Bordes dobles", "Kanji en los títulos"];

pub enum Action {
    None,
    Connect(String),
    Update,
}

#[derive(Clone, Copy)]
enum Cmd {
    Quit,
    Search,
    Connect,
    Pin,
    Tags,
    Add,
    Edit,
    Delete,
    Sort,
    Theme,
    Settings,
    Help,
    Up,
    Down,
}

pub struct App {
    pub store: Store,
    pub settings: Settings,
    pub state: State,
    pub mode: Mode,
    /// Índices de `store.hosts` que se ven, ya filtrados y ordenados.
    pub visible: Vec<usize>,
    pub selected: usize,
    pub query: String,
    pub sort_by_last: bool,
    pub message: Option<String>,
    pub quit: bool,
    /// Haiku a mostrar en el banner (`None` si está desactivado).
    pub haiku: Option<u64>,
}

impl App {
    pub fn new(main: &Path, settings: Settings, state: State) -> io::Result<App> {
        let mut app = App {
            store: Store::load(main)?,
            settings,
            state,
            mode: Mode::Normal,
            visible: Vec::new(),
            selected: 0,
            query: String::new(),
            sort_by_last: false,
            message: None,
            quit: false,
            haiku: None,
        };
        app.refresh(None);
        Ok(app)
    }

    pub fn selected_index(&self) -> Option<usize> {
        self.visible.get(self.selected).copied()
    }

    pub fn selected_host(&self) -> Option<&HostEntry> {
        self.selected_index().map(|i| &self.store.hosts[i])
    }

    pub fn last_used(&self, alias: &str) -> u64 {
        self.state.last_used.get(alias).copied().unwrap_or(0)
    }

    pub fn record_use(&mut self, alias: &str) {
        self.state.last_used.insert(alias.to_string(), settings::now_secs());
        if let Err(e) = settings::save_state(&self.state) {
            self.message = Some(format!("No se pudo guardar el estado: {e}"));
        }
    }

    /// Recalcula la lista visible. `prefer` es el alias que debe quedar seleccionado si sigue visible.
    pub fn refresh(&mut self, prefer: Option<String>) {
        let keep = prefer.or_else(|| self.selected_host().map(HostEntry::alias));
        let q = self.query.to_lowercase();
        let mut v: Vec<usize> = (0..self.store.hosts.len()).filter(|&i| q.is_empty() || fuzzy(&q, &haystack(&self.store.hosts[i]))).collect();
        let by_last = self.sort_by_last;
        v.sort_by(|&a, &b| {
            let (ha, hb) = (&self.store.hosts[a], &self.store.hosts[b]);
            hb.pinned.cmp(&ha.pinned).then_with(|| {
                if by_last {
                    self.last_used(&hb.alias()).cmp(&self.last_used(&ha.alias()))
                } else {
                    ha.alias().to_lowercase().cmp(&hb.alias().to_lowercase())
                }
            })
        });
        let pos = keep.and_then(|a| v.iter().position(|&i| self.store.hosts[i].alias() == a));
        self.selected = pos.unwrap_or(self.selected.min(v.len().saturating_sub(1)));
        self.visible = v;
    }

    pub fn key(&mut self, code: KeyCode) -> Action {
        self.message = None;
        match &self.mode {
            Mode::Normal => self.normal_key(code),
            Mode::Search => {
                self.search_key(code);
                Action::None
            }
            Mode::Form(_) => {
                self.form_key(code);
                Action::None
            }
            Mode::Confirm(i) => {
                let i = *i;
                self.mode = Mode::Normal;
                if code == KeyCode::Char('y') {
                    self.delete(i);
                }
                Action::None
            }
            Mode::ThemePick { index, original } => {
                let (index, original) = (*index, original.clone());
                self.theme_key(code, index, original);
                Action::None
            }
            Mode::Settings { row, .. } => {
                let row = *row;
                self.settings_key(code, row);
                Action::None
            }
            Mode::Help => {
                self.mode = Mode::Normal;
                Action::None
            }
            Mode::UpdateAsk(_) => {
                let accept = code == KeyCode::Char('y');
                self.mode = Mode::Normal;
                if accept { Action::Update } else { Action::None }
            }
        }
    }

    fn command(&self, code: KeyCode) -> Option<Cmd> {
        match code {
            KeyCode::Up => return Some(Cmd::Up),
            KeyCode::Down => return Some(Cmd::Down),
            _ => {}
        }
        let k = &self.settings.keys;
        let table: [(&String, Cmd); 14] = [
            (&k.quit, Cmd::Quit),
            (&k.search, Cmd::Search),
            (&k.connect, Cmd::Connect),
            (&k.pin, Cmd::Pin),
            (&k.tags, Cmd::Tags),
            (&k.add, Cmd::Add),
            (&k.edit, Cmd::Edit),
            (&k.delete, Cmd::Delete),
            (&k.sort, Cmd::Sort),
            (&k.theme, Cmd::Theme),
            (&k.settings, Cmd::Settings),
            (&k.help, Cmd::Help),
            (&k.up, Cmd::Up),
            (&k.down, Cmd::Down),
        ];
        table.into_iter().find(|(name, _)| parse_key(name) == Some(code)).map(|(_, c)| c)
    }

    fn normal_key(&mut self, code: KeyCode) -> Action {
        let Some(cmd) = self.command(code) else { return Action::None };
        match cmd {
            Cmd::Quit => self.quit = true,
            Cmd::Search => self.mode = Mode::Search,
            Cmd::Connect => {
                if let Some(alias) = self.selected_host().map(HostEntry::alias) {
                    return Action::Connect(alias);
                }
            }
            Cmd::Pin => self.toggle_pin(),
            Cmd::Tags => {
                if let Some(i) = self.selected_index() {
                    self.open_form(Some(i), TAGS);
                }
            }
            Cmd::Edit => {
                if let Some(i) = self.selected_index() {
                    self.open_form(Some(i), ALIAS);
                }
            }
            Cmd::Add => self.open_form(None, ALIAS),
            Cmd::Delete => self.ask_delete(),
            Cmd::Sort => {
                self.sort_by_last = !self.sort_by_last;
                self.refresh(None);
            }
            Cmd::Theme => self.open_theme_picker(),
            Cmd::Settings => {
                let s = &self.settings;
                let original = Prefs { ssh: s.ssh.clone(), banner: s.banner.clone(), updates: s.updates.clone(), ui: s.ui.clone(), theme: s.theme.clone(), haiku: self.haiku };
                self.mode = Mode::Settings { row: 0, original: Box::new(original) };
            }
            Cmd::Help => self.mode = Mode::Help,
            Cmd::Up => self.step(-1),
            Cmd::Down => self.step(1),
        }
        Action::None
    }

    fn open_theme_picker(&mut self) {
        let original = self.settings.theme.clone();
        let index = settings::presets().iter().position(|(_, t)| *t == original).unwrap_or(0);
        self.mode = Mode::ThemePick { index, original };
    }

    /// Mueve el selector y aplica el tema en vivo. Enter guarda; Esc vuelve al tema anterior.
    fn theme_key(&mut self, code: KeyCode, index: usize, original: Theme) {
        let presets = settings::presets();
        let last = presets.len() - 1;
        let i = match code {
            KeyCode::Up | KeyCode::Char('k') => index.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') => (index + 1).min(last),
            KeyCode::Enter => {
                self.mode = Mode::Normal;
                self.message = Some(match settings::save_theme(&self.settings.theme) {
                    Ok(()) => format!("Tema guardado: {}", presets[index].0),
                    Err(e) => format!("No se pudo guardar el tema: {e}"),
                });
                return;
            }
            KeyCode::Esc => {
                self.settings.theme = original;
                self.mode = Mode::Normal;
                return;
            }
            _ => index,
        };
        self.settings.theme = presets[i].1.clone();
        self.mode = Mode::ThemePick { index: i, original };
    }

    /// Valor que muestra cada fila del diálogo de ajustes.
    pub fn setting_values(&self) -> [String; 6] {
        let s = &self.settings;
        let yes_no = |b: bool| if b { "sí" } else { "no" }.to_string();
        let theme = settings::presets().into_iter().find(|(_, t)| *t == s.theme).map_or("Personalizado", |(n, _)| n);
        [s.ssh.launcher.clone(), theme.to_string(), yes_no(s.banner.haiku), yes_no(s.updates.check), yes_no(s.ui.double_border), yes_no(s.ui.kanji)]
    }

    /// ↑↓ eligen fila, ←→/Espacio cambian el valor y se aplica en vivo; Enter guarda y Esc deshace.
    fn settings_key(&mut self, code: KeyCode, row: usize) {
        let delta = match code {
            KeyCode::Up | KeyCode::Char('k') => return self.set_settings_row(row.saturating_sub(1)),
            KeyCode::Down | KeyCode::Char('j') => return self.set_settings_row((row + 1).min(SETTING_LABELS.len() - 1)),
            KeyCode::Left | KeyCode::Char('h') => -1,
            KeyCode::Right | KeyCode::Char('l') | KeyCode::Char(' ') => 1,
            KeyCode::Enter => {
                self.mode = Mode::Normal;
                self.message = Some(match settings::save_prefs(&self.settings) {
                    Ok(()) => "Ajustes guardados".into(),
                    Err(e) => format!("No se pudieron guardar los ajustes: {e}"),
                });
                return;
            }
            KeyCode::Esc => {
                if let Mode::Settings { original, .. } = std::mem::replace(&mut self.mode, Mode::Normal) {
                    let p = *original;
                    (self.settings.ssh, self.settings.banner, self.settings.updates, self.settings.ui, self.settings.theme) = (p.ssh, p.banner, p.updates, p.ui, p.theme);
                    self.haiku = p.haiku;
                }
                return;
            }
            _ => return,
        };
        let s = &mut self.settings;
        match row {
            0 => {
                let opts = settings::LAUNCHERS.map(String::from);
                s.ssh.launcher = cycle(&opts, &s.ssh.launcher, delta);
            }
            1 => {
                let opts: Vec<Theme> = settings::presets().into_iter().map(|(_, t)| t).collect();
                s.theme = cycle(&opts, &s.theme, delta);
            }
            2 => {
                s.banner.haiku = !s.banner.haiku;
                self.haiku = s.banner.haiku.then_some(self.haiku.unwrap_or(self.state.haiku_count));
            }
            3 => s.updates.check = !s.updates.check,
            4 => s.ui.double_border = !s.ui.double_border,
            _ => s.ui.kanji = !s.ui.kanji,
        }
    }

    fn set_settings_row(&mut self, next: usize) {
        if let Mode::Settings { row, .. } = &mut self.mode {
            *row = next;
        }
    }

    fn step(&mut self, delta: isize) {
        if !self.visible.is_empty() {
            self.selected = (self.selected as isize + delta).clamp(0, self.visible.len() as isize - 1) as usize;
        }
    }

    fn search_key(&mut self, code: KeyCode) {
        match code {
            KeyCode::Esc => {
                self.query.clear();
                self.mode = Mode::Normal;
                self.refresh(None);
            }
            KeyCode::Enter => self.mode = Mode::Normal,
            KeyCode::Backspace => {
                self.query.pop();
                self.refresh(None);
            }
            KeyCode::Up => self.step(-1),
            KeyCode::Down => self.step(1),
            KeyCode::Char(c) => {
                self.query.push(c);
                self.refresh(None);
            }
            _ => {}
        }
    }

    fn form_key(&mut self, code: KeyCode) {
        match code {
            KeyCode::Esc => self.mode = Mode::Normal,
            KeyCode::Enter => self.submit(),
            KeyCode::Tab | KeyCode::Down => self.with_form(|f| set_focus(f, (f.focus + 1) % LABELS.len())),
            KeyCode::BackTab | KeyCode::Up => self.with_form(|f| set_focus(f, (f.focus + LABELS.len() - 1) % LABELS.len())),
            KeyCode::Left => self.with_form(|f| f.cursor = f.cursor.saturating_sub(1)),
            KeyCode::Right => self.with_form(|f| f.cursor = (f.cursor + 1).min(f.values[f.focus].chars().count())),
            KeyCode::Home => self.with_form(|f| f.cursor = 0),
            KeyCode::End => self.with_form(|f| f.cursor = f.values[f.focus].chars().count()),
            KeyCode::Backspace => self.with_form(|f| {
                if f.cursor > 0 {
                    let v = &mut f.values[f.focus];
                    v.remove(byte_at(v, f.cursor - 1));
                    f.cursor -= 1;
                }
            }),
            KeyCode::Delete => self.with_form(|f| {
                let v = &mut f.values[f.focus];
                if f.cursor < v.chars().count() {
                    v.remove(byte_at(v, f.cursor));
                }
            }),
            KeyCode::Char(c) => self.with_form(|f| {
                let v = &mut f.values[f.focus];
                v.insert(byte_at(v, f.cursor), c);
                f.cursor += 1;
            }),
            _ => {}
        }
    }

    fn with_form(&mut self, edit: impl FnOnce(&mut Form)) {
        if let Mode::Form(form) = &mut self.mode {
            edit(form);
        }
    }

    fn open_form(&mut self, target: Option<usize>, focus: usize) {
        let mut form = Form { editing: target, focus, ..Default::default() };
        match target {
            Some(i) => {
                let h = &self.store.hosts[i];
                if !h.writable {
                    self.message = Some("Este host es de solo lectura".into());
                    return;
                }
                form.values = [
                    h.alias(),
                    h.hostname.clone().unwrap_or_default(),
                    h.user.clone().unwrap_or_default(),
                    h.port.clone().unwrap_or_default(),
                    h.identity_file.clone().unwrap_or_default(),
                    h.tags.join(","),
                ];
            }
            None => {
                if !self.store.docs[0].writable {
                    self.message = Some("El fichero principal es de solo lectura".into());
                    return;
                }
            }
        }
        form.cursor = form.values[form.focus].chars().count();
        self.mode = Mode::Form(form);
    }

    fn submit(&mut self) {
        let Mode::Form(mut form) = std::mem::replace(&mut self.mode, Mode::Normal) else { return };
        match self.save_form(&form) {
            Ok(alias) => self.message = Some(format!("Guardado {alias}")),
            Err(e) => {
                form.error = Some(e);
                self.mode = Mode::Form(form);
            }
        }
    }

    fn save_form(&mut self, form: &Form) -> Result<String, String> {
        let patterns: Vec<&str> = form.values[ALIAS].split_whitespace().collect();
        if patterns.is_empty() {
            return Err("El alias no puede estar vacío".into());
        }
        if patterns.iter().any(|p| p.contains(['*', '?', '!'])) {
            return Err("El alias no puede tener comodines".into());
        }
        let port = form.values[PORT].trim().to_string();
        if !port.is_empty() && port.parse::<u16>().is_err() {
            return Err("Puerto no válido".into());
        }
        let taken = self
            .store
            .hosts
            .iter()
            .enumerate()
            .any(|(i, h)| Some(i) != form.editing && h.patterns.iter().any(|p| patterns.contains(&p.as_str())));
        if taken {
            return Err("Ya existe un host con ese alias".into());
        }

        let alias = patterns.join(" ");
        let tags: Vec<String> = form.values[TAGS].split(',').map(str::trim).filter(|t| !t.is_empty()).map(String::from).collect();
        let fields = Fields {
            hostname: form.values[HOSTNAME].trim().to_string(),
            user: form.values[USER].trim().to_string(),
            port,
            identity_file: form.values[IDENTITY].trim().to_string(),
        };

        match form.editing {
            Some(i) => {
                let h = self.store.hosts[i].clone();
                if !h.writable {
                    return Err("Este host es de solo lectura".into());
                }
                self.apply(h.doc, |l| config::set_host(l, &h, &alias, &fields, &tags, h.pinned)).map_err(|e| e.to_string())?;
            }
            None => {
                let fields = Fields { identity_file: if fields.identity_file.is_empty() { DEFAULT_IDENTITY.into() } else { fields.identity_file }, ..fields };
                self.apply(0, |l| config::append_host(l, &alias, &fields, &tags, false)).map_err(|e| e.to_string())?;
            }
        }
        self.reload(Some(alias.clone())).map_err(|e| e.to_string())?;
        Ok(alias)
    }

    fn ask_delete(&mut self) {
        let Some(i) = self.selected_index() else { return };
        if self.store.hosts[i].writable {
            self.mode = Mode::Confirm(i);
        } else {
            self.message = Some("Este host es de solo lectura".into());
        }
    }

    fn delete(&mut self, i: usize) {
        let h = self.store.hosts[i].clone();
        let res = self.apply(h.doc, |l| config::remove_host(l, &h));
        self.finish(res, format!("Borrado {}", h.alias()), None);
    }

    fn toggle_pin(&mut self) {
        let Some(i) = self.selected_index() else { return };
        let h = self.store.hosts[i].clone();
        if !h.writable {
            self.message = Some("Este host es de solo lectura".into());
            return;
        }
        let res = self.apply(h.doc, |l| config::set_meta(l, &h, &h.tags, !h.pinned));
        let verb = if h.pinned { "Desfijado" } else { "Fijado" };
        self.finish(res, format!("{verb} {}", h.alias()), Some(h.alias()));
    }

    /// Aplica una edición sobre una copia de las líneas del fichero y la escribe a disco.
    fn apply(&self, doc: usize, edit: impl FnOnce(&mut Vec<String>)) -> io::Result<()> {
        let d = &self.store.docs[doc];
        let mut lines = d.lines.clone();
        edit(&mut lines);
        store::write_doc(&d.path, &lines)
    }

    fn finish(&mut self, res: io::Result<()>, ok: String, prefer: Option<String>) {
        let res = res.and_then(|()| self.reload(prefer));
        self.message = Some(match res {
            Ok(()) => ok,
            Err(e) => format!("Error: {e}"),
        });
    }

    /// Vuelve a leer los ficheros desde disco, conservando la selección si es posible.
    fn reload(&mut self, prefer: Option<String>) -> io::Result<()> {
        let keep = prefer.or_else(|| self.selected_host().map(HostEntry::alias));
        self.store = Store::load(&self.store.main)?;
        self.refresh(keep);
        Ok(())
    }
}

/// Palabras que el usuario busca: alias, `HostName` y etiquetas, en minúsculas.
fn haystack(h: &HostEntry) -> String {
    format!("{} {} {}", h.alias(), h.hostname.as_deref().unwrap_or(""), h.tags.join(" ")).to_lowercase()
}

/// Coincidencia difusa: los caracteres de `q` aparecen en `text` en el mismo orden.
fn fuzzy(q: &str, text: &str) -> bool {
    let mut it = text.chars();
    q.chars().all(|qc| it.any(|tc| tc == qc))
}

/// Traduce nombres de tecla de la configuración (`"enter"`, `"/"`, `"q"`) a `KeyCode`.
pub fn parse_key(name: &str) -> Option<KeyCode> {
    let mut chars = name.chars();
    if let (Some(c), None) = (chars.next(), chars.next()) {
        return Some(KeyCode::Char(c));
    }
    match name.to_ascii_lowercase().as_str() {
        "enter" => Some(KeyCode::Enter),
        "esc" => Some(KeyCode::Esc),
        "tab" => Some(KeyCode::Tab),
        "space" => Some(KeyCode::Char(' ')),
        "up" => Some(KeyCode::Up),
        "down" => Some(KeyCode::Down),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fuzzy_matches_subsequence() {
        assert!(fuzzy("wb", "web-prod-db"));
        assert!(!fuzzy("bw", "web"));
        assert!(fuzzy("", "anything"));
    }

    fn type_text(app: &mut App, text: &str) {
        for c in text.chars() {
            app.key(KeyCode::Char(c));
        }
    }

    #[test]
    fn add_pin_delete_flow_writes_config_to_disk() {
        let dir = std::env::temp_dir().join(format!("kaido-app-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config");
        std::fs::write(&path, "Host web\n    HostName 10.0.0.5\n").unwrap();

        let mut app = App::new(&path, Settings::default(), State::default()).unwrap();
        assert_eq!(app.visible.len(), 1);

        // Añadir "db" con HostName.
        app.key(KeyCode::Char('a'));
        type_text(&mut app, "db");
        app.key(KeyCode::Tab);
        type_text(&mut app, "db.internal");
        app.key(KeyCode::Enter);
        assert!(matches!(app.mode, Mode::Normal), "error: {:?}", app.message);
        assert_eq!(app.store.hosts.len(), 2);
        assert_eq!(app.selected_host().map(HostEntry::alias).as_deref(), Some("db"));

        // Fijar "db": pasa al principio y queda marcado en el fichero.
        app.key(KeyCode::Char('p'));
        assert!(std::fs::read_to_string(&path).unwrap().contains("# kaido: pinned\nHost db"));
        assert_eq!(app.selected_host().map(HostEntry::alias).as_deref(), Some("db"));

        // Borrar "db" con confirmación.
        app.key(KeyCode::Char('d'));
        app.key(KeyCode::Char('y'));
        assert_eq!(app.store.hosts.len(), 1);
        assert_eq!(app.store.hosts[0].alias(), "web");
        let text = std::fs::read_to_string(&path).unwrap();
        assert_eq!(text, "Host web\n    HostName 10.0.0.5\n");
        assert_eq!(std::fs::read_to_string(dir.join("config.original.backup")).unwrap(), "Host web\n    HostName 10.0.0.5\n");

        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn new_host_without_identity_saves_default() {
        let dir = std::env::temp_dir().join(format!("kaido-identity-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config");
        std::fs::write(&path, "").unwrap();

        let mut app = App::new(&path, Settings::default(), State::default()).unwrap();
        app.key(KeyCode::Char('a'));
        type_text(&mut app, "nuevo");
        app.key(KeyCode::Enter);
        assert!(matches!(app.mode, Mode::Normal), "error: {:?}", app.message);
        assert_eq!(app.store.hosts[0].identity_file.as_deref(), Some(DEFAULT_IDENTITY));

        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn update_dialog_accepts_only_y() {
        let mut app = App::new(Path::new("/nonexistent/config"), Settings::default(), State::default()).unwrap();
        app.mode = Mode::UpdateAsk("9.9.9".into());
        assert!(matches!(app.key(KeyCode::Char('n')), Action::None));
        assert!(matches!(app.mode, Mode::Normal));
        app.mode = Mode::UpdateAsk("9.9.9".into());
        assert!(matches!(app.key(KeyCode::Char('y')), Action::Update));
        assert!(matches!(app.mode, Mode::Normal));
    }

    #[test]
    fn theme_picker_previews_and_escape_restores() {
        let mut app = App::new(Path::new("/nonexistent/config"), Settings::default(), State::default()).unwrap();
        let before = app.settings.theme.clone();
        app.key(KeyCode::Char('T'));
        assert!(matches!(app.mode, Mode::ThemePick { index: 0, .. }));
        app.key(KeyCode::Down);
        assert_eq!(app.settings.theme, settings::presets()[1].1);
        app.key(KeyCode::Esc);
        assert!(matches!(app.mode, Mode::Normal));
        assert_eq!(app.settings.theme, before);
    }

    #[test]
    fn settings_dialog_changes_live_and_escape_restores() {
        let mut app = App::new(Path::new("/nonexistent/config"), Settings::default(), State::default()).unwrap();
        app.haiku = Some(3);
        app.key(KeyCode::Char('c'));
        assert!(matches!(app.mode, Mode::Settings { row: 0, .. }));
        app.key(KeyCode::Right);
        assert_eq!(app.settings.ssh.launcher, "kitten");
        app.key(KeyCode::Left);
        app.key(KeyCode::Left);
        assert_eq!(app.settings.ssh.launcher, "ssh");
        app.key(KeyCode::Down);
        app.key(KeyCode::Right);
        assert_eq!(app.settings.theme, settings::presets()[1].1);
        app.key(KeyCode::Down);
        app.key(KeyCode::Char(' '));
        assert!(!app.settings.banner.haiku && app.haiku.is_none());
        app.key(KeyCode::Down);
        app.key(KeyCode::Char(' '));
        assert!(!app.settings.updates.check);
        app.key(KeyCode::Down);
        app.key(KeyCode::Char(' '));
        app.key(KeyCode::Down);
        app.key(KeyCode::Char(' '));
        assert!(!app.settings.ui.double_border && !app.settings.ui.kanji);
        assert_eq!(app.setting_values(), ["ssh", "Clásico", "no", "no", "no", "no"].map(String::from));
        app.key(KeyCode::Esc);
        assert!(matches!(app.mode, Mode::Normal));
        assert_eq!(app.settings.ssh.launcher, "auto");
        assert_eq!(app.settings.theme, Theme::default());
        assert!(app.settings.banner.haiku && app.settings.updates.check);
        assert_eq!(app.settings.ui, settings::Ui::default());
        assert_eq!(app.haiku, Some(3));
    }

    #[test]
    fn help_opens_with_question_mark_and_any_key_closes() {
        let mut app = App::new(Path::new("/nonexistent/config"), Settings::default(), State::default()).unwrap();
        app.key(KeyCode::Char('?'));
        assert!(matches!(app.mode, Mode::Help));
        // La tecla que cierra la ayuda no ejecuta su comando (q no sale).
        app.key(KeyCode::Char('q'));
        assert!(matches!(app.mode, Mode::Normal) && !app.quit);
    }

    #[test]
    fn form_cursor_edits_in_place() {
        let mut app = App::new(Path::new("/nonexistent/config"), Settings::default(), State::default()).unwrap();
        app.key(KeyCode::Char('a'));
        type_text(&mut app, "ac");
        let form = |app: &App| match &app.mode {
            Mode::Form(f) => (f.values[0].clone(), f.cursor),
            _ => panic!("no form"),
        };
        assert_eq!(form(&app), ("ac".into(), 2));
        app.key(KeyCode::Left);
        app.key(KeyCode::Char('b'));
        assert_eq!(form(&app), ("abc".into(), 2));
        app.key(KeyCode::Backspace);
        assert_eq!(form(&app), ("ac".into(), 1));
        app.key(KeyCode::Delete);
        assert_eq!(form(&app), ("a".into(), 1));
        app.key(KeyCode::Home);
        app.key(KeyCode::Right);
        app.key(KeyCode::Right);
        assert_eq!(form(&app).1, 1);
    }

    #[test]
    fn parses_key_names() {
        assert_eq!(parse_key("enter"), Some(KeyCode::Enter));
        assert_eq!(parse_key("/"), Some(KeyCode::Char('/')));
        assert_eq!(parse_key("Esc"), Some(KeyCode::Esc));
        assert_eq!(parse_key("nope"), None);
    }
}
