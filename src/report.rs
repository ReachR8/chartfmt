//! Check independent YAML documents separately. Within an uncertain document,
//! only a verified prefix can change.
use crate::{Config, Diagnostic, format_with, mapping, scan, structure, template};

#[derive(Debug)]
pub struct Report {
    pub output: String,
    pub issue: Option<Diagnostic>,
    pub skipped: bool,
}
fn skipped(src: &str, line: usize, reason: &'static str) -> Report {
    Report {
        output: src.to_owned(),
        issue: Some(Diagnostic { line, reason }),
        skipped: true,
    }
}

impl Diagnostic {
    pub fn hint(&self) -> &'static str {
        match self.reason {
            "too many reachable branches" => {
                "The 2,048-path limit was exceeded. Review independent conditionals or split independent resources into separate files."
            }
            "right trim can join YAML lines" | "indent could join YAML lines" => {
                "Inspect the rendered line break around the trim marker with helm template."
            }
            "invalid or unsupported YAML" => {
                "Check the YAML syntax and indentation in each rendered branch."
            }
            "tabs or unsupported line endings" => {
                "Check indentation for tabs and use LF or CRLF line endings."
            }
            "unsupported Helm action or whitespace trim"
            | "unsupported helper pipeline or indentation"
            | "multiple template actions on a line" => {
                "Review the action and its whitespace with helm template before editing manually."
            }
            _ => "Inspect the indicated construct and preview verified edits with --diff.",
        }
    }
}

pub fn analyze(src: &str) -> Report {
    analyze_with(src, &Config::default())
}
pub fn analyze_with(src: &str, config: &Config) -> Report {
    if src.contains("{{")
        && src.lines().any(|line| line == "---")
        && let Some(report) = documents(src, config)
    {
        return report;
    }
    single(src, config)
}

fn single(src: &str, config: &Config) -> Report {
    let reason = match format_with(src, config) {
        Ok(output) => {
            return Report {
                output,
                issue: None,
                skipped: false,
            };
        }
        Err(reason) => reason,
    };
    let actions = match scan::scan(src) {
        Ok(a) => a,
        Err(_) => {
            return skipped(
                src,
                src.lines()
                    .position(|s| scan::scan(s).is_err())
                    .map_or(1, |i| i + 1),
                reason,
            );
        }
    };
    let blocks = match structure::blocks(&actions) {
        Ok(b) => b,
        Err(e) => return skipped(src, e.line, e.reason),
    };
    if reason == "unmatched comment terminator outside helper definitions" {
        let mut last = 0;
        for a in &actions {
            if let Some(pos) = src[last..a.offset].find("*/}}") {
                return skipped(
                    src,
                    src[..last + pos].bytes().filter(|&c| c == b'\n').count() + 1,
                    reason,
                );
            }
            last = a.offset + a.text.len();
        }
    }
    if actions.is_empty() && reason == "invalid or unsupported YAML" {
        let mut parser = yaml_rust2::parser::Parser::new_from_str(src);
        loop {
            match parser.next_token() {
                Err(e) => return skipped(src, e.marker().line(), reason),
                Ok((yaml_rust2::parser::Event::StreamEnd, _)) => break,
                _ => {}
            }
        }
    }
    // Physical lines inside a multiline comment are not separate actions.
    let mut through = 0;
    let mut starts = actions.iter().filter(|a| a.text.contains('\n')).peekable();
    let line = src
        .lines()
        .enumerate()
        .find_map(|(i, text)| {
            let n = i + 1;
            while let Some(a) = starts.next_if(|a| a.line == n) {
                through = a.line + a.text.matches('\n').count();
            }
            (n > through && template::classify(text).err() == Some(reason)).then_some(n)
        })
        .or_else(|| {
            if reason != "right trim can join YAML lines" {
                return None;
            }
            // Prefer a double trim immediately followed by a literal mapping.
            // A leading guard or license comment is rarely the offending line.
            let mut trims = actions.iter().filter(|a| a.right);
            let first = trims.clone().next()?;
            let likely = trims.find(|a| {
                a.left
                    && !a.body().starts_with("/*")
                    && src[a.offset + a.text.len()..]
                        .trim_start()
                        .lines()
                        .next()
                        .is_some_and(|line| mapping(line).is_some())
            });
            Some(likely.unwrap_or(first).line)
        })
        .unwrap_or_else(|| {
            actions
                .iter()
                .find(|a| !a.body().starts_with("/*"))
                .map_or(1, |a| a.line)
        });
    if actions.is_empty()
        || matches!(
            reason,
            "invalid or unsupported YAML"
                | "YAML differs in a template branch"
                | "template actions changed"
                | "tabs or unsupported line endings"
                | "right trim can join YAML lines"
                | "action in block scalar"
                | "multiline template action"
        )
    {
        return skipped(src, line, reason);
    }
    // Helpers can emit arbitrary strings. Exclude entire definitions, including delimiters.
    let mut start = 0;
    let mut end = 0;
    let mut found = false;
    let mut locked_until = 0;
    for (i, raw) in src.split_inclusive('\n').enumerate() {
        let n = i + 1;
        let s = raw.trim_end_matches(['\r', '\n']);
        if !found
            && n > locked_until
            && let Some(b) = blocks
                .iter()
                .find(|b| actions[b.open].line == n && matches!(b.kind, "define" | "block"))
        {
            locked_until = actions[b.close].line;
        }
        if !found
            && (n <= locked_until
                || s.trim().is_empty()
                || s.starts_with('#')
                || s == "---"
                || (s.starts_with("{{")
                    && s.ends_with("}}")
                    && (matches!(
                        template::classify(s),
                        Ok(template::Line::If | template::Line::Comment)
                    ))))
        {
            start += raw.len();
            end = start;
            continue;
        }
        if s.contains("{{") || s.starts_with(' ') {
            break;
        }
        let Some((_, value)) = mapping(s) else { break };
        if value.is_empty()
            || !value
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._/-".contains(&b))
        {
            break;
        }
        found = true;
        end += raw.len();
    }
    if !found || src[end..].trim_start().starts_with("{{-") {
        return skipped(src, line, reason);
    }
    let Ok(prefix) = format_with(&src[start..end], config) else {
        return skipped(src, line, reason);
    };
    let output = [&src[..start], &prefix, &src[end..]].concat();
    Report {
        output,
        issue: Some(Diagnostic { line, reason }),
        skipped: false,
    }
}

// A document boundary must be literal, outside every action and block,
// and unreachable by whitespace trimming on either side.
fn documents(src: &str, config: &Config) -> Option<Report> {
    let actions = scan::scan(src).ok()?;
    let blocks = structure::blocks(&actions).ok()?;
    let mut parts = vec![];
    let mut start = 0;
    let mut line = 1;
    let mut offset = 0;
    let mut next = 0;
    let mut depth = 0;
    let mut edges = vec![0i32; actions.len()];
    for b in blocks {
        edges[b.open] += 1;
        edges[b.close] -= 1;
    }
    for (i, raw) in src.split_inclusive('\n').enumerate() {
        while next < actions.len() && actions[next].offset + actions[next].text.len() <= offset {
            depth += edges[next];
            next += 1;
        }
        if raw.trim_end_matches(['\r', '\n']) == "---"
            && depth == 0
            && actions.get(next).is_none_or(|a| a.offset >= offset)
            && !src[..offset].trim_end().ends_with("-}}")
            && !src[offset + raw.len()..].trim_start().starts_with("{{-")
        {
            parts.push((line, &src[start..offset], raw));
            start = offset + raw.len();
            line = i + 2;
        }
        offset += raw.len();
    }
    if parts.is_empty() {
        return None;
    }
    parts.push((line, &src[start..], ""));
    let mut output = String::with_capacity(src.len());
    let mut issue = None;
    let mut verified = false;
    for (line, part, separator) in parts {
        let result = single(part, config);
        if !result.skipped
            && part
                .lines()
                .any(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#'))
        {
            verified = true
        }
        if let Some(mut diag) = result.issue {
            diag.line += line - 1;
            issue.get_or_insert(diag);
        }
        output.push_str(&result.output);
        output.push_str(separator);
    }
    Some(Report {
        output,
        issue,
        skipped: issue.is_some() && !verified,
    })
}
