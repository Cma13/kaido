//! Cómo se lanza la conexión: `kitten ssh` dentro de kitty, o `ssh` en cualquier otro caso (ADR pendiente, decisión Q9).

use std::env;

/// `launcher` viene de `[ssh] launcher` en config.toml: `auto`, `kitten` o `ssh`.
pub fn launch_argv(launcher: &str, alias: &str, in_kitty: bool, kitten_on_path: bool) -> Vec<String> {
    let use_kitten = match launcher {
        "kitten" => true,
        "ssh" => false,
        _ => in_kitty && kitten_on_path,
    };
    // Un alias con varios patrones usa el primero: ssh solo acepta un host.
    let host = alias.split_whitespace().next().unwrap_or(alias);
    let mut argv: Vec<String> = if use_kitten { vec!["kitten".into(), "ssh".into()] } else { vec!["ssh".into()] };
    argv.push(host.to_string());
    argv
}

pub fn in_kitty() -> bool {
    env::var_os("KITTY_WINDOW_ID").is_some()
}

pub fn on_path(bin: &str) -> bool {
    env::var_os("PATH").is_some_and(|p| env::split_paths(&p).any(|d| d.join(bin).is_file()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_uses_kitten_only_inside_kitty_with_kitten_installed() {
        assert_eq!(launch_argv("auto", "web", true, true), ["kitten", "ssh", "web"]);
        assert_eq!(launch_argv("auto", "web", true, false), ["ssh", "web"]);
        assert_eq!(launch_argv("auto", "web", false, true), ["ssh", "web"]);
    }

    #[test]
    fn explicit_launcher_wins() {
        assert_eq!(launch_argv("ssh", "web", true, true), ["ssh", "web"]);
        assert_eq!(launch_argv("kitten", "web", false, false), ["kitten", "ssh", "web"]);
    }

    #[test]
    fn multi_pattern_alias_connects_to_first_pattern() {
        assert_eq!(launch_argv("ssh", "web api", false, false), ["ssh", "web"]);
    }
}
