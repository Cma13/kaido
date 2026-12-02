mod app;
mod config;
mod haiku;
mod settings;
mod ssh;
mod store;
mod ui;
mod update;

use std::io::{self, stdout};
use std::process::Command;
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::Duration;

use crossterm::event::{self, Event, KeyEventKind, KeyboardEnhancementFlags, PopKeyboardEnhancementFlags, PushKeyboardEnhancementFlags};
use crossterm::cursor::SetCursorStyle;
use crossterm::execute;
use ratatui::DefaultTerminal;

use app::{Action, App, Mode};

fn main() -> io::Result<()> {
    if std::env::args().nth(1).as_deref() == Some("update") {
        return update::run();
    }
    let main_path = settings::ssh_config_path();
    let (settings, warning) = match settings::load_settings() {
        Ok(s) => (s, None),
        Err(e) => (Default::default(), Some(e)),
    };
    let latest = settings.updates.check.then(spawn_version_check);
    let mut state = settings::load_state();
    // Cada arranque muestra el siguiente haiku de la batería.
    let haiku = settings.banner.haiku.then(|| {
        let n = state.haiku_count;
        state.haiku_count += 1;
        let _ = settings::save_state(&state);
        n
    });
    let mut app = App::new(&main_path, settings, state)?;
    app.haiku = haiku;
    app.message = warning;

    let (mut term, mut enhanced) = enter();
    let result = event_loop(&mut app, &mut term, &mut enhanced, latest.as_ref());
    leave(enhanced);
    result
}

/// Activa la TUI. El protocolo de teclado de kitty se activa solo si el terminal lo soporta.
fn enter() -> (DefaultTerminal, bool) {
    let enhanced = crossterm::terminal::supports_keyboard_enhancement().unwrap_or(false);
    let term = ratatui::init();
    // Cursor de bloque fijo: anula el parpadeo que el terminal aplique por su cuenta.
    let _ = execute!(stdout(), SetCursorStyle::SteadyBlock);
    if enhanced {
        let _ = execute!(stdout(), PushKeyboardEnhancementFlags(KeyboardEnhancementFlags::DISAMBIGUATE_ESCAPE_CODES));
    }
    (term, enhanced)
}

fn leave(enhanced: bool) {
    if enhanced {
        let _ = execute!(stdout(), PopKeyboardEnhancementFlags);
    }
    let _ = execute!(stdout(), SetCursorStyle::DefaultUserShape);
    ratatui::restore();
}

/// Consulta la última versión en segundo plano; el resultado llega por el canal cuando esté listo.
fn spawn_version_check() -> Receiver<String> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        if let Some(v) = update::latest_version() {
            let _ = tx.send(v);
        }
    });
    rx
}

fn event_loop(app: &mut App, term: &mut DefaultTerminal, enhanced: &mut bool, latest: Option<&Receiver<String>>) -> io::Result<()> {
    // Versión nueva pendiente de preguntar; se muestra cuando no hay otro diálogo abierto.
    let mut pending: Option<String> = None;
    while !app.quit {
        if let Some(Ok(v)) = latest.map(|rx| rx.try_recv()) {
            if update::is_newer(&v, env!("CARGO_PKG_VERSION")) {
                pending = Some(v);
            }
        }
        if matches!(app.mode, Mode::Normal) {
            if let Some(v) = pending.take() {
                app.mode = Mode::UpdateAsk(v);
            }
        }
        term.draw(|f| ui::draw(f, app))?;
        // Sin teclas, despierta cada 250 ms para mostrar el aviso de versión cuando llegue.
        if !event::poll(Duration::from_millis(250))? {
            continue;
        }
        let Event::Key(key) = event::read()? else { continue };
        if key.kind != KeyEventKind::Press {
            continue;
        }
        match app.key(key.code) {
            Action::Connect(alias) => connect(app, term, enhanced, &alias),
            Action::Update => {
                // Sale de la TUI para que cargo muestre su salida; main restaura el terminal después.
                leave(*enhanced);
                *enhanced = false;
                return update::run();
            }
            Action::None => {}
        }
    }
    Ok(())
}

/// Suspende la TUI, ejecuta ssh con la terminal real y la vuelve a activar.
fn connect(app: &mut App, term: &mut DefaultTerminal, enhanced: &mut bool, alias: &str) {
    leave(*enhanced);
    let argv = ssh::launch_argv(&app.settings.ssh.launcher, alias, ssh::in_kitty(), ssh::on_path("kitten"));
    let status = Command::new(&argv[0]).args(&argv[1..]).status();
    (*term, *enhanced) = enter();
    match status {
        Ok(_) => app.record_use(alias),
        Err(e) => app.message = Some(format!("No se pudo lanzar {}: {e}", argv[0])),
    }
}
