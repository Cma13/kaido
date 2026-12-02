//! Comprobación de nuevas versiones y reinstalación (`kaido update`). Usa `curl` y `cargo`, sin dependencias HTTP.

use std::io;
use std::process::Command;

pub const REPO: &str = "https://github.com/Cma13/kaido";
const LATEST_API: &str = "https://api.github.com/repos/Cma13/kaido/releases/latest";

/// Última versión publicada (sin la `v`), o `None` si no se pudo consultar.
pub fn latest_version() -> Option<String> {
    let out = Command::new("curl").args(["-fsSL", "--max-time", "5", LATEST_API]).output().ok()?;
    if !out.status.success() {
        return None;
    }
    parse_tag(&String::from_utf8_lossy(&out.stdout)).map(String::from)
}

/// Extrae `v0.3.0` de `"tag_name": "v0.3.0"` en la respuesta de la API y devuelve `0.3.0`.
fn parse_tag(json: &str) -> Option<&str> {
    let rest = json.split_once("\"tag_name\"")?.1.trim_start().strip_prefix(':')?.trim_start().strip_prefix('"')?;
    let end = rest.find('"')?;
    Some(rest[..end].trim_start_matches('v'))
}

/// `true` si `latest` es mayor que `current` (ambos `x.y.z`).
pub fn is_newer(latest: &str, current: &str) -> bool {
    fn parts(v: &str) -> Option<[u32; 3]> {
        let mut it = v.split('.').map(|p| p.parse::<u32>().ok());
        let r = [it.next()??, it.next()??, it.next()??];
        it.next().is_none().then_some(r)
    }
    matches!((parts(latest), parts(current)), (Some(a), Some(b)) if a > b)
}

/// Reinstala desde GitHub en la misma carpeta que este binario (`<root>/bin/kaido`).
pub fn run() -> io::Result<()> {
    let mut cmd = Command::new("cargo");
    cmd.args(["install", "--git", REPO, "--locked", "--force"]);
    if let Some(root) = std::env::current_exe().ok().and_then(|exe| exe.parent()?.parent().map(|r| r.to_path_buf())) {
        cmd.arg("--root").arg(root);
    }
    if !cmd.status()?.success() {
        return Err(io::Error::other("la actualización falló"));
    }
    println!("kaido actualizado.");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_tag_from_api_json() {
        let json = "{\n  \"tag_name\": \"v0.3.0\",\n  \"name\": \"x\"\n}";
        assert_eq!(parse_tag(json), Some("0.3.0"));
        assert_eq!(parse_tag("{}"), None);
    }

    #[test]
    fn compares_versions_numerically() {
        assert!(is_newer("0.10.0", "0.9.0"));
        assert!(is_newer("0.3.0", "0.2.0"));
        assert!(!is_newer("0.2.0", "0.2.0"));
        assert!(!is_newer("0.1.0", "0.2.0"));
        assert!(!is_newer("basura", "0.2.0"));
    }
}
