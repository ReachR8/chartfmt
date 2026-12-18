use serde_json::{Value, json};
use std::io::{self, Write};

pub fn first_change(before: &str, after: &str) -> usize {
    before
        .split_inclusive('\n')
        .zip(after.split_inclusive('\n'))
        .take_while(|(a, b)| a == b)
        .count()
        + 1
}

pub fn diff(name: &str, before: &str, after: &str, color: bool) -> io::Result<()> {
    let mut out = io::stdout().lock();
    let diff = similar::TextDiff::from_lines(before, after);
    let mut unified = diff.unified_diff();
    unified.header(&format!("a/{name}"), &format!("b/{name}"));
    if !color {
        return write!(out, "{unified}");
    }
    for (n, line) in unified.to_string().split_inclusive('\n').enumerate() {
        let code = match line.as_bytes().first() {
            _ if n < 2 => "1",
            Some(b'+') => "32",
            Some(b'-') => "31",
            Some(b'@') => "36",
            _ => {
                write!(out, "{line}")?;
                continue;
            }
        };
        let body = line.trim_end_matches(['\r', '\n']);
        let visible = if n >= 2 && matches!(code, "31" | "32") {
            body.trim_end_matches(' ')
        } else {
            body
        };
        write!(out, "\x1b[{code}m{visible}")?;
        if visible != body {
            write!(out, "\x1b[7m{}", &body[visible.len()..])?;
        }
        write!(out, "\x1b[0m")?;
        if line.ends_with('\n') {
            writeln!(out)?;
        }
    }
    Ok(())
}

fn finding(row: &Value) -> Option<(&str, usize, String)> {
    let status = row["status"].as_str()?;
    if matches!(status, "clean" | "excluded") {
        return None;
    }
    let reason = row["reason"].as_str().unwrap_or("needs formatting");
    let hint = row["hint"].as_str().unwrap_or("");
    Some((
        status,
        row["line"].as_u64().unwrap_or(1).max(1) as usize,
        format!("chartfmt: {reason} {hint}").trim_end().to_owned(),
    ))
}
fn escape(s: &str) -> String {
    s.replace('%', "%25")
        .replace('\r', "%0D")
        .replace('\n', "%0A")
}
pub fn github(rows: &[Value]) -> io::Result<()> {
    let mut out = io::stdout().lock();
    for row in rows {
        if let Some((_, line, text)) = finding(row) {
            let file = escape(row["path"].as_str().unwrap())
                .replace(':', "%3A")
                .replace(',', "%2C");
            writeln!(
                out,
                "::error file={file},line={line},title=chartfmt::{}",
                escape(&text)
            )?;
        }
    }
    Ok(())
}

fn uri(name: &str) -> String {
    let path = std::path::Path::new(name);
    if let Ok(dir) = std::env::current_dir() {
        let absolute = dir.join(path);
        if let Ok(url) = url::Url::from_file_path(&absolute) {
            if absolute.starts_with(&dir)
                && let Ok(base) = url::Url::from_directory_path(&dir)
                && let Some(rel) = base.make_relative(&url)
            {
                return rel;
            }
            return url.into();
        }
    }
    name.replace('\\', "/")
}
pub fn sarif(rows: &[Value]) -> io::Result<()> {
    let rules = ["changed", "partial", "skipped", "failed"];
    let results: Vec<_> = rows
        .iter()
        .filter_map(|row| {
            let (status, line, text) = finding(row)?;
            let path = uri(row["path"].as_str()?);
            Some(
                json!({"ruleId":format!("chartfmt/{status}"), "level":"error",
                "message":{"text":text},"locations":[{"physicalLocation":{
                    "artifactLocation":{"uri":path},"region":{"startLine":line}
                }}]}),
            )
        })
        .collect();
    let rules:Vec<_>=rules.iter().map(|s|json!({"id":format!("chartfmt/{s}"),"shortDescription":{"text":format!("chartfmt {s}")}})).collect();
    let log = json!({"version":"2.1.0","$schema":"https://json.schemastore.org/sarif-2.1.0.json",
        "runs":[{"tool":{"driver":{"name":"chartfmt","version":env!("CARGO_PKG_VERSION"),
        "informationUri":env!("CARGO_PKG_REPOSITORY"),"rules":rules}},"results":results}]});
    writeln!(io::stdout(), "{log}")
}
