//! Parser y editor de `~/.ssh/config` que conserva el texto original (ADR 0001).
//! Solo entiende `Host`, `Match`, `Include` y las directivas que editamos; el resto es texto opaco.

#[derive(Debug, Clone, PartialEq, Default)]
pub struct HostEntry {
    /// Índice del fichero (`Doc` del `Store`) donde está declarado.
    pub doc: usize,
    pub patterns: Vec<String>,
    /// False si hay comodines o negación, o si el fichero no es escribible.
    pub writable: bool,
    pub hostname: Option<String>,
    pub user: Option<String>,
    pub port: Option<String>,
    pub identity_file: Option<String>,
    pub tags: Vec<String>,
    pub pinned: bool,
    /// Línea de la directiva `Host`.
    pub line: usize,
    /// Línea del comentario `# kaido:` justo encima del `Host`, si existe.
    pub meta_line: Option<usize>,
    /// Fin exclusivo del bloque, sin líneas en blanco finales.
    pub end: usize,
}

impl HostEntry {
    pub fn alias(&self) -> String {
        self.patterns.join(" ")
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Fields {
    pub hostname: String,
    pub user: String,
    pub port: String,
    pub identity_file: String,
}

pub struct Parsed {
    pub hosts: Vec<HostEntry>,
    pub includes: Vec<String>,
}

const MANAGED: [&str; 4] = ["hostname", "user", "port", "identityfile"];

pub fn split(text: &str) -> Vec<String> {
    text.split('\n').map(String::from).collect()
}

pub fn join(lines: &[String]) -> String {
    lines.join("\n")
}

pub fn parse(lines: &[String]) -> Parsed {
    let mut hosts = Vec::new();
    let mut includes = Vec::new();
    let mut current: Option<HostEntry> = None;
    // Comentario `# kaido:` de la línea anterior: (línea, etiquetas, pinned).
    let mut meta: Option<(usize, Vec<String>, bool)> = None;

    for (i, raw) in lines.iter().enumerate() {
        let line = raw.trim();
        let prev_meta = meta.take().filter(|(j, _, _)| j + 1 == i);
        if let Some((tags, pinned)) = parse_meta(line) {
            meta = Some((i, tags, pinned));
            continue;
        }
        let Some((kw, args)) = split_directive(line) else { continue };
        match kw.as_str() {
            "host" | "match" => {
                let start = prev_meta.as_ref().map_or(i, |(j, _, _)| *j);
                close(&mut current, &mut hosts, lines, start);
                if kw == "host" {
                    let patterns: Vec<String> = args.split_whitespace().map(unquote).collect();
                    let writable = !patterns.iter().any(|p| p.contains(['*', '?', '!']));
                    let (tags, pinned, meta_line) = match prev_meta {
                        Some((j, tags, pinned)) => (tags, pinned, Some(j)),
                        None => (Vec::new(), false, None),
                    };
                    current = Some(HostEntry { patterns, writable, tags, pinned, line: i, meta_line, ..Default::default() });
                }
            }
            "include" => includes.extend(args.split_whitespace().map(unquote)),
            _ => {
                if let Some(h) = current.as_mut() {
                    let value = unquote(args);
                    let slot = match kw.as_str() {
                        "hostname" => &mut h.hostname,
                        "user" => &mut h.user,
                        "port" => &mut h.port,
                        "identityfile" => &mut h.identity_file,
                        _ => continue,
                    };
                    // ssh usa el primer valor que encuentra.
                    if slot.is_none() {
                        *slot = Some(value);
                    }
                }
            }
        }
    }
    close(&mut current, &mut hosts, lines, lines.len());
    Parsed { hosts, includes }
}

/// Reemplaza el bloque de un host: reescribe alias, campos y metadatos, y conserva el resto del bloque.
pub fn set_host(lines: &mut Vec<String>, h: &HostEntry, alias: &str, fields: &Fields, tags: &[String], pinned: bool) {
    let start = h.meta_line.unwrap_or(h.line);
    let mut block: Vec<String> = meta_text(tags, pinned).into_iter().collect();
    block.push(format!("Host {alias}"));
    push_fields(&mut block, fields);
    block.extend(lines[h.line + 1..h.end].iter().filter(|raw| !managed(raw.as_str())).cloned());
    let _: Vec<String> = lines.splice(start..h.end, block).collect();
}

/// Cambia solo las etiquetas y el favorito, sin tocar el resto del bloque.
pub fn set_meta(lines: &mut Vec<String>, h: &HostEntry, tags: &[String], pinned: bool) {
    match (h.meta_line, meta_text(tags, pinned)) {
        (Some(m), Some(text)) => lines[m] = text,
        (Some(m), None) => {
            lines.remove(m);
        }
        (None, Some(text)) => lines.insert(h.line, text),
        (None, None) => {}
    }
}

/// Añade un host al final del fichero, con una línea en blanco de separación.
pub fn append_host(lines: &mut Vec<String>, alias: &str, fields: &Fields, tags: &[String], pinned: bool) {
    if lines.last().is_some_and(|l| l.is_empty()) {
        lines.pop();
    }
    if !lines.is_empty() {
        lines.push(String::new());
    }
    lines.extend(meta_text(tags, pinned));
    lines.push(format!("Host {alias}"));
    push_fields(lines, fields);
    lines.push(String::new());
}

/// Borra el bloque, su comentario y la línea en blanco que lo separaba del bloque anterior.
pub fn remove_host(lines: &mut Vec<String>, h: &HostEntry) {
    let mut start = h.meta_line.unwrap_or(h.line);
    if start > 0 && lines[start - 1].trim().is_empty() {
        start -= 1;
    }
    let _ = lines.drain(start..h.end);
}

fn close(current: &mut Option<HostEntry>, hosts: &mut Vec<HostEntry>, lines: &[String], start: usize) {
    if let Some(mut h) = current.take() {
        let mut end = start;
        while end > h.line + 1 && lines[end - 1].trim().is_empty() {
            end -= 1;
        }
        h.end = end;
        hosts.push(h);
    }
}

fn push_fields(out: &mut Vec<String>, f: &Fields) {
    for (key, val) in [("HostName", &f.hostname), ("User", &f.user), ("Port", &f.port), ("IdentityFile", &f.identity_file)] {
        if !val.is_empty() {
            out.push(format!("    {key} {val}"));
        }
    }
}

fn meta_text(tags: &[String], pinned: bool) -> Option<String> {
    if tags.is_empty() && !pinned {
        return None;
    }
    let mut s = "# kaido:".to_string();
    if !tags.is_empty() {
        s.push_str(&format!(" tags={}", tags.join(",")));
    }
    if pinned {
        s.push_str(" pinned");
    }
    Some(s)
}

fn managed(line: &str) -> bool {
    split_directive(line.trim()).is_some_and(|(kw, _)| MANAGED.contains(&kw.as_str()))
}

/// Separa `Keyword arg...` o `Keyword=arg`. Devuelve `None` para líneas vacías o comentarios.
fn split_directive(line: &str) -> Option<(String, &str)> {
    if line.is_empty() || line.starts_with('#') {
        return None;
    }
    let idx = line.find(|c: char| c.is_whitespace() || c == '=')?;
    let (kw, rest) = line.split_at(idx);
    let args = rest.trim_start_matches(|c: char| c.is_whitespace() || c == '=').trim();
    Some((kw.to_ascii_lowercase(), args))
}

/// Lee `# kaido: tags=a,b pinned` (y el antiguo `# kittyssh:`, que se reescribe como `kaido` al guardar).
fn parse_meta(line: &str) -> Option<(Vec<String>, bool)> {
    let line = line.strip_prefix('#')?.trim_start();
    let rest = line.strip_prefix("kaido:").or_else(|| line.strip_prefix("kittyssh:"))?;
    let mut tags = Vec::new();
    let mut pinned = false;
    for tok in rest.split_whitespace() {
        if tok == "pinned" {
            pinned = true;
        } else if let Some(list) = tok.strip_prefix("tags=") {
            tags.extend(list.split(',').filter(|t| !t.is_empty()).map(String::from));
        }
    }
    Some((tags, pinned))
}

fn unquote(s: &str) -> String {
    s.trim().trim_matches('"').to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "\
# config personal
Host *
    ServerAliveInterval 60

# kaido: tags=prod,db pinned
Host web
    HostName 10.0.0.5
    user deploy
    Port=2222
    IdentityFile \"~/.ssh/id_ed25519\"

Host dev-*
    User dev

Match host bastion
    User root

Host db
    HostName db.internal
    hostname ignored.example
";

    fn parsed(text: &str) -> Vec<HostEntry> {
        parse(&split(text)).hosts
    }

    #[test]
    fn round_trip_keeps_original_text() {
        assert_eq!(join(&split(SAMPLE)), SAMPLE);
    }

    #[test]
    fn lists_hosts_and_marks_wildcards_read_only() {
        let hosts = parsed(SAMPLE);
        let names: Vec<(String, bool)> = hosts.iter().map(|h| (h.alias(), h.writable)).collect();
        assert_eq!(names, [("*".to_string(), false), ("web".into(), true), ("dev-*".into(), false), ("db".into(), true)]);
    }

    #[test]
    fn reads_directives_case_insensitive_first_value_wins() {
        let hosts = parsed(SAMPLE);
        let web = &hosts[1];
        assert_eq!(web.hostname.as_deref(), Some("10.0.0.5"));
        assert_eq!(web.user.as_deref(), Some("deploy"));
        assert_eq!(web.port.as_deref(), Some("2222"));
        assert_eq!(web.identity_file.as_deref(), Some("~/.ssh/id_ed25519"));
        assert_eq!(hosts[3].hostname.as_deref(), Some("db.internal"));
    }

    #[test]
    fn reads_metadata_comment_directly_above_host() {
        let hosts = parsed(SAMPLE);
        assert_eq!(hosts[1].tags, ["prod", "db"]);
        assert!(hosts[1].pinned);
        assert_eq!(hosts[1].meta_line, Some(4));
        assert!(!hosts[3].pinned);
    }

    #[test]
    fn metadata_separated_by_blank_line_is_not_attached() {
        let hosts = parsed("# kaido: pinned\n\nHost a\n");
        assert!(parsed("# kittyssh: pinned\nHost a\n")[0].pinned);
        assert!(!hosts[0].pinned);
        assert_eq!(hosts[0].meta_line, None);
    }

    #[test]
    fn match_blocks_are_not_listed() {
        let hosts = parsed(SAMPLE);
        assert!(hosts.iter().all(|h| h.alias() != "bastion"));
        assert_eq!(hosts[2].user.as_deref(), Some("dev"));
    }

    #[test]
    fn block_end_excludes_trailing_blank_lines() {
        let hosts = parsed(SAMPLE);
        assert_eq!(hosts[1].end, 10);
    }

    #[test]
    fn set_host_rewrites_fields_and_keeps_other_lines() {
        let mut lines = split(SAMPLE);
        let web = parsed(SAMPLE)[1].clone();
        let fields = Fields { hostname: "new.example".into(), port: "22".into(), ..Default::default() };
        set_host(&mut lines, &web, "web", &fields, &["x".to_string()], false);
        let out = join(&lines);
        assert!(out.contains("# kaido: tags=x\nHost web\n    HostName new.example\n    Port 22\n"));
        assert!(!out.contains("User deploy"));
        assert!(out.contains("# config personal"));
        assert!(out.contains("Match host bastion"));
        let hosts = parse(&lines).hosts;
        assert_eq!(hosts[1].hostname.as_deref(), Some("new.example"));
    }

    #[test]
    fn set_meta_unpin_keeps_tags_and_clearing_all_removes_comment() {
        let web = parsed(SAMPLE)[1].clone();

        let mut lines = split(SAMPLE);
        set_meta(&mut lines, &web, &web.tags, false);
        let hosts = parse(&lines).hosts;
        assert!(!hosts[1].pinned);
        assert_eq!(hosts[1].tags, ["prod", "db"]);

        let mut lines = split(SAMPLE);
        set_meta(&mut lines, &web, &[], false);
        assert!(!join(&lines).contains("# kaido:"));
        assert_eq!(parse(&lines).hosts[1].meta_line, None);
    }

    #[test]
    fn append_host_adds_block_with_trailing_newline() {
        let mut lines = split("Host a\n");
        let fields = Fields { hostname: "1.2.3.4".into(), ..Default::default() };
        append_host(&mut lines, "b", &fields, &["x".to_string()], false);
        assert_eq!(join(&lines), "Host a\n\n# kaido: tags=x\nHost b\n    HostName 1.2.3.4\n");
    }

    #[test]
    fn remove_host_drops_block_and_its_comment() {
        let mut lines = split(SAMPLE);
        let web = parsed(SAMPLE)[1].clone();
        remove_host(&mut lines, &web);
        let names: Vec<String> = parse(&lines).hosts.iter().map(HostEntry::alias).collect();
        assert_eq!(names, ["*", "dev-*", "db"]);
        assert!(!join(&lines).contains("kaido"));
    }
}
