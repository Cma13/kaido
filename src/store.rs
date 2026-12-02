//! Carga `~/.ssh/config` y sus `Include`, y escribe con copias de seguridad (ADR 0001).

use std::collections::HashSet;
use std::fs;
use std::io::{self, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::config::{self, HostEntry};
use crate::settings::home;

const MAX_DEPTH: usize = 5;
const MAX_BACKUPS: usize = 10;

pub struct Doc {
    pub path: PathBuf,
    pub lines: Vec<String>,
    pub writable: bool,
}

/// Todos los ficheros de configuración cargados. `docs[0]` es siempre el fichero principal.
pub struct Store {
    pub main: PathBuf,
    pub docs: Vec<Doc>,
    pub hosts: Vec<HostEntry>,
}

impl Store {
    pub fn load(main: &Path) -> io::Result<Store> {
        let base = main.parent().map(Path::to_path_buf).unwrap_or_default();
        let mut docs: Vec<Doc> = Vec::new();
        let mut hosts: Vec<HostEntry> = Vec::new();
        let mut queue: Vec<(PathBuf, usize)> = vec![(main.to_path_buf(), 0)];
        let mut seen = HashSet::new();
        let mut next = 0;

        while next < queue.len() {
            let (path, depth) = queue[next].clone();
            next += 1;
            if !seen.insert(path.clone()) {
                continue;
            }
            let text = match fs::read_to_string(&path) {
                Ok(t) => t,
                Err(e) if depth == 0 && e.kind() == io::ErrorKind::NotFound => String::new(),
                Err(e) if depth == 0 => return Err(e),
                Err(_) => continue, // un Include que no se puede leer se ignora, como hace ssh
            };
            let writable = fs::metadata(&path).map_or(true, |m| !m.permissions().readonly());
            let parsed = config::parse(&config::split(&text));
            let d = docs.len();
            hosts.extend(parsed.hosts.into_iter().map(|mut h| {
                h.doc = d;
                h.writable &= writable;
                h
            }));
            if depth < MAX_DEPTH {
                for pat in &parsed.includes {
                    queue.extend(expand_include(pat, &base).into_iter().map(|p| (p, depth + 1)));
                }
            }
            docs.push(Doc { path, lines: config::split(&text), writable });
        }
        Ok(Store { main: main.to_path_buf(), docs, hosts })
    }
}

/// Resuelve un `Include`: `~/`, rutas relativas a `~/.ssh` y comodín `*` en el nombre del fichero.
fn expand_include(pattern: &str, base: &Path) -> Vec<PathBuf> {
    let path = match pattern.strip_prefix("~/") {
        Some(rest) => home().join(rest),
        None => PathBuf::from(pattern),
    };
    let full = if path.is_absolute() { path } else { base.join(path) };
    let (Some(dir), Some(name)) = (full.parent(), full.file_name().and_then(|n| n.to_str())) else {
        return Vec::new();
    };
    if !name.contains('*') {
        return if full.is_file() { vec![full.clone()] } else { Vec::new() };
    }
    let mut found: Vec<PathBuf> = match fs::read_dir(dir) {
        Ok(rd) => rd
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| glob_match(name, n)))
            .collect(),
        Err(_) => Vec::new(),
    };
    found.sort();
    found
}

/// Comodín `*` (cero o más caracteres), suficiente para `Include conf.d/*.conf`.
fn glob_match(pattern: &str, s: &str) -> bool {
    let parts: Vec<&str> = pattern.split('*').collect();
    if parts.len() == 1 {
        return pattern == s;
    }
    let (first, last) = (parts[0], parts[parts.len() - 1]);
    if s.len() < first.len() + last.len() || !s.starts_with(first) || !s.ends_with(last) {
        return false;
    }
    let mut rest = &s[first.len()..s.len() - last.len()];
    for mid in &parts[1..parts.len() - 1] {
        match rest.find(*mid) {
            Some(p) => rest = &rest[p + mid.len()..],
            None => return false,
        }
    }
    true
}

/// Escribe el fichero de forma atómica, con copia de seguridad previa y permisos preservados.
pub fn write_doc(path: &Path, lines: &[String]) -> io::Result<()> {
    let dir = path.parent().unwrap_or(Path::new("."));
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "config".into());
    let existed = path.exists();
    if existed {
        backup(dir, &name, path)?;
    }
    let tmp = dir.join(format!(".{name}.kaido.tmp"));
    {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(config::join(lines).as_bytes())?;
        f.sync_all()?;
    }
    let perms = if existed { fs::metadata(path)?.permissions() } else { fs::Permissions::from_mode(0o600) };
    fs::set_permissions(&tmp, perms)?;
    fs::rename(&tmp, path)
}

/// Una copia única del original (`<name>.original.backup`) y copias con marca de tiempo, máximo 10.
fn backup(dir: &Path, name: &str, path: &Path) -> io::Result<()> {
    let original = dir.join(format!("{name}.original.backup"));
    if !original.exists() {
        fs::copy(path, &original)?;
    }
    let mut secs = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let mut target = dir.join(format!("{name}-{secs}-kaido.backup"));
    while target.exists() {
        secs += 1;
        target = dir.join(format!("{name}-{secs}-kaido.backup"));
    }
    fs::copy(path, &target)?;
    prune(dir, name)
}

fn prune(dir: &Path, name: &str) -> io::Result<()> {
    let prefix = format!("{name}-");
    let mut backups: Vec<PathBuf> = fs::read_dir(dir)?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with(&prefix) && n.ends_with("-kaido.backup"))
        })
        .collect();
    backups.sort();
    while backups.len() > MAX_BACKUPS {
        fs::remove_file(backups.remove(0))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glob_matches_star_patterns() {
        assert!(glob_match("*.conf", "a.conf"));
        assert!(glob_match("a*b", "ab"));
        assert!(glob_match("a*b*c", "axxbyyc"));
        assert!(!glob_match("x*", "y"));
        assert!(!glob_match("a*b", "a"));
        assert!(glob_match("plain", "plain"));
    }

    #[test]
    fn write_keeps_original_backup_and_adds_rolling_backup() {
        let dir = std::env::temp_dir().join(format!("kaido-store-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config");
        fs::write(&path, "Host a\n").unwrap();

        write_doc(&path, &config::split("Host b\n")).unwrap();
        write_doc(&path, &config::split("Host c\n")).unwrap();

        assert_eq!(fs::read_to_string(dir.join("config.original.backup")).unwrap(), "Host a\n");
        assert_eq!(fs::read_to_string(&path).unwrap(), "Host c\n");
        let rolling = fs::read_dir(&dir).unwrap().filter_map(|e| e.ok()).filter(|e| e.file_name().to_string_lossy().ends_with("-kaido.backup")).count();
        assert!(rolling >= 1);
        fs::remove_dir_all(&dir).unwrap();
    }
}
