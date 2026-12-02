//! Dibujo de la TUI. Lee el estado de `App` y no cambia nada.

use ratatui::{
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, BorderType, Clear, List, ListItem, ListState, Paragraph},
    Frame,
};

use crate::app::{App, Form, Mode, DEFAULT_IDENTITY, IDENTITY, LABELS, SETTING_LABELS, TAGS};
use crate::config::HostEntry;
use crate::haiku;
use crate::settings::{self, now_secs, Settings};

#[derive(Clone, Copy)]
struct Colors {
    bg: Color,
    accent: Color,
    muted: Color,
    pinned: Color,
    readonly: Color,
    error: Color,
    selection: Color,
    input: Color,
    /// No son colores, pero viajan con ellos a cada marco: ver `frame`.
    border: BorderType,
    kanji: bool,
}

impl From<&Settings> for Colors {
    fn from(s: &Settings) -> Self {
        let t = &s.theme;
        Colors {
            bg: color(&t.bg),
            accent: color(&t.accent),
            muted: color(&t.muted),
            pinned: color(&t.pinned),
            readonly: color(&t.readonly),
            error: color(&t.error),
            selection: color(&t.selection),
            input: color(&t.input),
            border: if s.ui.double_border { BorderType::Double } else { BorderType::Plain },
            kanji: s.ui.kanji,
        }
    }
}

/// Nombre de color (`cyan`) o hexadecimal (`#6c7086`). Un valor desconocido cae al color por defecto.
fn color(s: &str) -> Color {
    s.parse().unwrap_or(Color::Reset)
}

const CARMINE: Color = Color::Rgb(0xc9, 0x2a, 0x4a);

pub fn draw(f: &mut Frame, app: &App) {
    let colors = Colors::from(&app.settings);
    f.render_widget(Block::default().style(Style::default().bg(colors.bg)), f.area());
    let [banner, header, body, footer] = Layout::vertical([
        Constraint::Length(if app.haiku.is_some() { 2 } else { 0 }),
        Constraint::Length(1),
        Constraint::Min(3),
        Constraint::Length(1),
    ])
    .areas(f.area());
    let [list_area, detail_area] = Layout::horizontal([Constraint::Percentage(55), Constraint::Percentage(45)]).areas(body);

    if let Some(n) = app.haiku {
        draw_banner(f, banner, n);
    }
    draw_header(f, header, app, colors);
    draw_list(f, list_area, app, colors);
    draw_details(f, detail_area, app, colors);
    draw_footer(f, footer, app, colors);

    match &app.mode {
        Mode::Form(form) => draw_form(f, form, colors),
        Mode::Confirm(i) => draw_confirm(f, app, *i, colors),
        Mode::UpdateAsk(v) => draw_update_ask(f, v, colors),
        Mode::ThemePick { index, .. } => draw_theme_picker(f, *index, colors),
        Mode::Settings { row, .. } => draw_settings(f, app, *row, colors),
        Mode::Help => draw_help(f, &app.settings, colors),
        Mode::Normal | Mode::Search => {}
    }
}

fn draw_banner(f: &mut Frame, area: Rect, n: u64) {
    let (ja, es) = haiku::at(n);
    let lines = vec![
        Line::styled(ja, Style::default().fg(CARMINE).add_modifier(Modifier::BOLD)),
        Line::styled(es, Style::default().add_modifier(Modifier::ITALIC)),
    ];
    f.render_widget(Paragraph::new(lines).centered(), area);
}

fn draw_header(f: &mut Frame, area: Rect, app: &App, c: Colors) {
    let order = if app.sort_by_last { "último uso" } else { "alias" };
    let mut spans = vec![Span::styled(
        format!(" kaido · {} hosts · orden: {order}", app.visible.len()),
        Style::default().fg(c.accent).add_modifier(Modifier::BOLD),
    )];
    if matches!(app.mode, Mode::Search) || !app.query.is_empty() {
        spans.push(Span::styled(format!("   / {}", app.query), Style::default().fg(c.accent)));
        if matches!(app.mode, Mode::Search) {
            spans.push(Span::styled("█", Style::default().fg(c.accent)));
        }
    }
    f.render_widget(Paragraph::new(Line::from(spans)), area);
}

fn draw_list(f: &mut Frame, area: Rect, app: &App, c: Colors) {
    let items: Vec<ListItem> = app
        .visible
        .iter()
        .map(|&i| {
            let h = &app.store.hosts[i];
            let mut spans = vec![if h.pinned {
                Span::styled("★ ", Style::default().fg(c.pinned))
            } else {
                Span::raw("  ")
            }];
            spans.push(Span::styled(h.alias(), Style::default().add_modifier(Modifier::BOLD)));
            spans.push(Span::styled(format!("  {}", target(h)), Style::default().fg(c.muted)));
            if !h.tags.is_empty() {
                spans.push(Span::styled(format!("  [{}]", h.tags.join(",")), Style::default().fg(c.accent)));
            }
            if !h.writable {
                spans.push(Span::styled("  ro", Style::default().fg(c.readonly)));
            }
            ListItem::new(Line::from(spans))
        })
        .collect();

    let list = List::new(items)
        .block(frame("接続 · Hosts", c))
        .highlight_style(Style::default().bg(c.selection).add_modifier(Modifier::BOLD))
        .highlight_symbol("▸ ");
    let mut state = ListState::default().with_selected(app.selected_index().map(|_| app.selected));
    f.render_stateful_widget(list, area, &mut state);
}

/// `usuario@host:puerto`, como lo vería ssh.
fn target(h: &HostEntry) -> String {
    let mut s = String::new();
    if let Some(u) = &h.user {
        s.push_str(u);
        s.push('@');
    }
    s.push_str(&h.hostname.clone().unwrap_or_else(|| h.alias()));
    if let Some(p) = &h.port {
        s.push(':');
        s.push_str(p);
    }
    s
}

fn draw_details(f: &mut Frame, area: Rect, app: &App, c: Colors) {
    let lines: Vec<Line> = match app.selected_host() {
        None => vec![Line::raw("Sin hosts. Pulsa a para añadir uno.")],
        Some(h) => {
            let last = app.last_used(&h.alias());
            let used = if last == 0 { "nunca".to_string() } else { format!("hace {}", ago(now_secs().saturating_sub(last))) };
            let rows = [
                ("Alias", h.alias()),
                ("HostName", h.hostname.clone().unwrap_or_else(|| "(alias)".into())),
                ("Usuario", h.user.clone().unwrap_or_else(|| "-".into())),
                ("Puerto", h.port.clone().unwrap_or_else(|| "-".into())),
                ("IdentityFile", h.identity_file.clone().unwrap_or_else(|| "-".into())),
                ("Etiquetas", h.tags.join(", ")),
                ("Favorito", if h.pinned { "sí".into() } else { "no".into() }),
                ("Editable", if h.writable { "sí".into() } else { "no, solo lectura".into() }),
                ("Último uso", used),
                ("Archivo", app.store.docs[h.doc].path.display().to_string()),
            ];
            rows.into_iter()
                .map(|(k, v)| Line::from(vec![Span::styled(format!("{k:>12}  "), Style::default().fg(c.muted)), Span::raw(v)]))
                .collect()
        }
    };
    f.render_widget(Paragraph::new(lines).block(frame("詳細 · Detalles", c)), area);
}

fn ago(secs: u64) -> String {
    match secs {
        s if s < 60 => format!("{s}s"),
        s if s < 3600 => format!("{}m", s / 60),
        s if s < 86400 => format!("{}h", s / 3600),
        s => format!("{}d", s / 86400),
    }
}

fn draw_footer(f: &mut Frame, area: Rect, app: &App, c: Colors) {
    let muted = Style::default().fg(c.muted);
    let (text, style) = match (&app.message, &app.mode) {
        (Some(m), _) => (m.clone(), Style::default().fg(c.accent)),
        (None, Mode::Search) => ("Escribe para filtrar · Enter aceptar · Esc limpiar".into(), muted),
        (None, Mode::Form(_)) => ("↑↓/Tab campo · Enter guardar · Esc cancelar".into(), muted),
        (None, Mode::Confirm(_)) => ("y confirmar borrado · cualquier otra tecla cancela".into(), muted),
        (None, Mode::UpdateAsk(_)) => ("y actualizar ahora · cualquier otra tecla cancela".into(), muted),
        (None, Mode::ThemePick { .. }) => ("↑↓ probar · Enter guardar · Esc cancelar".into(), muted),
        (None, Mode::Help) => ("Cualquier tecla cierra la ayuda".into(), muted),
        (None, Mode::Settings { .. }) => ("↑↓ elegir · ←→/Espacio cambiar · Enter guardar · Esc cancelar".into(), muted),
        (None, Mode::Normal) => (hints(&app.settings), muted),
    };
    f.render_widget(Paragraph::new(text).style(style), area);
}

/// Solo los atajos principales, para que quepan en pantallas estrechas; el resto está en la ayuda.
fn hints(s: &Settings) -> String {
    let k = &s.keys;
    format!(
        "{}/{} mover · {} conectar · {} buscar · {} ayuda · {} salir",
        k.up, k.down, k.connect, k.search, k.help, k.quit
    )
}

/// Todos los atajos, con las teclas configuradas por el usuario.
fn shortcuts(s: &Settings) -> Vec<(String, &'static str)> {
    let k = &s.keys;
    vec![
        (format!("{}/{} ↑↓", k.up, k.down), "Moverse por la lista"),
        (k.connect.clone(), "Conectar"),
        (k.search.clone(), "Buscar"),
        (k.add.clone(), "Añadir host"),
        (k.edit.clone(), "Editar host"),
        (k.tags.clone(), "Editar etiquetas"),
        (k.pin.clone(), "Fijar o desfijar favorito"),
        (k.delete.clone(), "Borrar host"),
        (k.sort.clone(), "Ordenar por alias o último uso"),
        (k.theme.clone(), "Elegir tema"),
        (k.settings.clone(), "Ajustes"),
        (k.help.clone(), "Esta ayuda"),
        (k.quit.clone(), "Salir"),
    ]
}

fn draw_help(f: &mut Frame, s: &Settings, c: Colors) {
    let rows = shortcuts(s);
    let area = centered(f.area(), 46, rows.len() as u16 + 2);
    clear(f, area, c);
    let lines: Vec<Line> = rows
        .into_iter()
        .map(|(key, what)| {
            Line::from(vec![
                Span::styled(format!(" {key:>10}  "), Style::default().fg(c.accent).add_modifier(Modifier::BOLD)),
                Span::raw(what),
            ])
        })
        .collect();
    f.render_widget(Paragraph::new(lines).block(frame("案内 · Ayuda", c)), area);
}

fn draw_form(f: &mut Frame, form: &Form, c: Colors) {
    const WIDTH: u16 = 66;
    // Ancho interior menos bordes (2) y la etiqueta con separador ("{label:>12}: ", 14 columnas).
    const LABEL_WIDTH: u16 = 14;
    const VALUE_WIDTH: usize = WIDTH as usize - 2 - LABEL_WIDTH as usize;
    // Campos separados por una línea en blanco, más una línea en blanco antes del error.
    let height = 2 + (2 * LABELS.len() as u16 - 1) + 1 + u16::from(form.error.is_some());
    let area = centered(f.area(), WIDTH, height);
    clear(f, area, c);
    let title = if form.editing.is_some() { frame("編集 · Editar host", c) } else { frame("新規 · Nuevo host", c) };
    let band = Style::default().bg(c.input);
    // Desplazamiento horizontal del campo activo para que el cursor siempre se vea.
    let scroll = form.cursor.saturating_sub(VALUE_WIDTH - 1);
    let fields: Vec<Line> = LABELS
        .iter()
        .enumerate()
        .map(|(i, label)| {
            let focus = i == form.focus;
            let label_style = if focus {
                Style::default().fg(c.accent).add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(c.muted)
            };
            let mut spans = vec![Span::styled(format!("{label:>12}: "), label_style)];
            let value = &form.values[i];
            let placeholder = match i {
                IDENTITY if form.editing.is_none() => Some(DEFAULT_IDENTITY),
                TAGS => Some("separadas por comas: prod, db"),
                _ => None,
            }
            .filter(|_| value.is_empty());
            let mut used = 0;
            if let Some(text) = placeholder {
                spans.push(Span::styled(text, band.fg(c.muted)));
                used += text.chars().count();
            } else {
                let shown: String = value.chars().skip(if focus { scroll } else { 0 }).collect();
                used += shown.chars().count();
                spans.push(Span::styled(shown, band));
            }
            spans.push(Span::styled(" ".repeat(VALUE_WIDTH.saturating_sub(used)), band));
            Line::from(spans)
        })
        .collect();
    let mut lines = Vec::new();
    for (i, field) in fields.into_iter().enumerate() {
        if i > 0 {
            lines.push(Line::raw(""));
        }
        lines.push(field);
    }
    lines.push(Line::raw(""));
    if let Some(e) = &form.error {
        lines.push(Line::styled(e.clone(), Style::default().fg(c.error)));
    }
    f.render_widget(Paragraph::new(lines).block(title), area);
    // Cursor real del terminal, fijo (sin parpadeo: ver `enter` en main.rs), sobre el campo activo.
    let x = (area.x + 1 + LABEL_WIDTH + (form.cursor - scroll) as u16).min(area.right().saturating_sub(2));
    let y = area.y + 1 + 2 * form.focus as u16;
    f.set_cursor_position((x, y));
}

fn draw_confirm(f: &mut Frame, app: &App, i: usize, c: Colors) {
    let area = centered(f.area(), 50, 3);
    clear(f, area, c);
    let text = format!("¿Borrar {}? (y/n)", app.store.hosts[i].alias());
    f.render_widget(
        Paragraph::new(text).style(Style::default().fg(c.error)).block(frame("確認 · Confirmar", c)),
        area,
    );
}

fn draw_update_ask(f: &mut Frame, latest: &str, c: Colors) {
    let area = centered(f.area(), 64, 3);
    clear(f, area, c);
    let text = format!("Nueva versión {latest} (tienes {}). ¿Actualizar ahora? (y/n)", env!("CARGO_PKG_VERSION"));
    f.render_widget(
        Paragraph::new(text).style(Style::default().fg(c.accent)).block(frame("更新 · Actualizar", c)),
        area,
    );
}

fn draw_theme_picker(f: &mut Frame, index: usize, c: Colors) {
    let presets = settings::presets();
    let area = centered(f.area(), 30, presets.len() as u16 + 2);
    clear(f, area, c);
    let lines: Vec<Line> = presets
        .iter()
        .enumerate()
        .map(|(i, (name, _))| {
            let style = if i == index {
                Style::default().fg(c.accent).bg(c.selection).add_modifier(Modifier::BOLD)
            } else {
                Style::default()
            };
            Line::styled(format!(" {name}"), style)
        })
        .collect();
    f.render_widget(Paragraph::new(lines).block(frame("配色 · Tema", c)), area);
}

fn draw_settings(f: &mut Frame, app: &App, row: usize, c: Colors) {
    let values = app.setting_values();
    // Filas, línea en blanco y nota sobre el aviso de versiones.
    let area = centered(f.area(), 56, SETTING_LABELS.len() as u16 + 4);
    clear(f, area, c);
    let mut lines: Vec<Line> = SETTING_LABELS
        .iter()
        .zip(&values)
        .enumerate()
        .map(|(i, (label, value))| {
            let line = Line::from(vec![
                Span::raw(format!(" {label:<27}")),
                Span::styled(format!("‹ {value} ›"), Style::default().fg(c.accent).add_modifier(Modifier::BOLD)),
            ]);
            if i == row { line.style(Style::default().bg(c.selection)) } else { line }
        })
        .collect();
    lines.push(Line::raw(""));
    lines.push(Line::styled(" El aviso de versiones se aplica al próximo arranque.", Style::default().fg(c.muted)));
    f.render_widget(Paragraph::new(lines).block(frame("設定 · Ajustes", c)), area);
}

/// Marco (doble o simple según ajustes) con título "kanji · texto"; sin kanji queda solo el texto.
fn frame(title: &str, c: Colors) -> Block<'static> {
    let title = if c.kanji { title } else { title.split_once(" · ").map_or(title, |(_, t)| t) };
    Block::bordered()
        .border_type(c.border)
        .border_style(Style::default().fg(c.accent))
        .title(format!(" {title} "))
        .title_style(Style::default().fg(c.accent).add_modifier(Modifier::BOLD))
}

/// Borra el área y la pinta con el fondo del tema.
fn clear(f: &mut Frame, area: Rect, c: Colors) {
    f.render_widget(Clear, area);
    f.render_widget(Block::default().style(Style::default().bg(c.bg)), area);
}

fn centered(area: Rect, w: u16, h: u16) -> Rect {
    let w = w.min(area.width);
    let h = h.min(area.height);
    Rect::new(area.x + (area.width - w) / 2, area.y + (area.height - h) / 2, w, h)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{Settings, State};
    use ratatui::{backend::TestBackend, Terminal};
    use std::path::Path;

    #[test]
    fn frame_shows_banner_and_themed_borders() {
        let mut app = App::new(Path::new("/nonexistent/config"), Settings::default(), State::default()).unwrap();
        app.haiku = Some(0);
        let mut term = Terminal::new(TestBackend::new(80, 24)).unwrap();
        term.draw(|f| draw(f, &app)).unwrap();
        let buf = term.backend().buffer().clone();
        let text: Vec<String> = (0..24).map(|y| (0..80).map(|x| buf[(x, y)].symbol().to_string()).collect()).collect();
        for line in &text {
            println!("{}", line.trim_end());
        }
        // Los caracteres anchos ocupan dos celdas: se comparan sin espacios.
        let row0 = text[0].replace(' ', "");
        assert!(crate::haiku::HAIKU.iter().any(|(ja, _)| row0.contains(&ja.replace(' ', ""))));
        assert!(text[3].contains('╔'));

        app.settings.ui.double_border = false;
        app.settings.ui.kanji = false;
        term.draw(|f| draw(f, &app)).unwrap();
        let buf = term.backend().buffer().clone();
        let row3: String = (0..80).map(|x| buf[(x, 3)].symbol().to_string()).collect();
        assert!(row3.contains('┌') && row3.contains("Hosts") && !row3.contains('接'));
    }
}
