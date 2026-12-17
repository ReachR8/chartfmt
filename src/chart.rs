//! Resolve local guards, validation-only helpers and known line boundaries. Never execute Go templates.
use crate::{Config, Report, analyze_with, format_with, scan, structure};
use std::collections::HashMap;

/// Named definitions from one chart's templates. Ambiguous names are unusable.
#[derive(Default)]
pub struct ChartHelpers {
    definitions: HashMap<String, Option<String>>,
    includes: HashMap<String, Include>,
    invalid: bool,
}

impl ChartHelpers {
    /// Disable all resolution if an expected chart helper could not be read.
    pub fn invalidate(&mut self) {
        self.invalid = true;
    }

    /// Index definitions from one trusted local helper source. Add all
    /// helpers for a chart before analyzing its manifests.
    pub fn add(&mut self, src: &str) {
        if !src.contains("define") {
            return;
        }
        let Ok(actions) = scan::scan(src) else {
            self.invalid = true;
            return;
        };
        let Ok(blocks) = structure::blocks(&actions) else {
            self.invalid = true;
            return;
        };
        for block in blocks.iter().filter(|b| b.kind == "define") {
            let open = &actions[block.open];
            let close = &actions[block.close];
            let Some(name) = open.body().strip_prefix("define ").map(str::trim) else {
                continue;
            };
            let source = &src[open.offset + open.text.len()..close.offset];
            let body = source.trim();
            let shape = if self.definitions.contains_key(name) || source.len() > 64 * 1024 {
                Include::Unknown
            } else {
                shape(src, &actions[block.open..=block.close], source)
            };
            self.includes.insert(name.to_owned(), shape);
            // The guard consumes leading whitespace. Its first enabled line
            // supplies the newline removed at the call site.
            let usable = close.left
                && body.starts_with("{{- if ")
                && body.ends_with("{{- end }}")
                && body.len() <= 64 * 1024
                && !body.contains("-}}");
            self.definitions
                .entry(name.to_owned())
                .and_modify(|v| *v = None)
                .or_insert_with(|| usable.then(|| body.to_owned()));
        }
    }

    /// Analyze a manifest using this chart's guarded mapping definitions.
    /// Unresolved or ambiguous calls retain their standalone diagnostics.
    pub fn analyze(&self, src: &str, config: &Config) -> Report {
        let fallback = analyze_with(src, config);
        if self.invalid
            || src.contains("# chartfmt-")
            || self.definitions.is_empty()
            || !(src.contains("{{- template ") || src.contains("include "))
            || fallback.issue.is_none()
        {
            return fallback;
        }
        self.document(src, config)
            .or_else(|| self.resolve(src, config))
            .unwrap_or(fallback)
    }

    // A complete document delegated to one local definition can be checked
    // without substituting its body into caller text. Do not equate arbitrary
    // standalone includes, loops or adjacent calls with a complete document.
    fn document(&self, src: &str, config: &Config) -> Option<Report> {
        if src.contains(['\t', '\0']) || src.replace("\r\n", "").contains('\r') {
            return None;
        }
        let actions = scan::scan(src).ok()?;
        structure::blocks(&actions).ok()?;
        let mut previous = 0;
        let mut document = None;
        for a in &actions {
            if !src[previous..a.offset].trim().is_empty() {
                return None;
            }
            previous = a.offset + a.text.len();
            let body = a.body();
            if body.starts_with("/*")
                || body == "end"
                || body
                    .strip_prefix("if ")
                    .is_some_and(crate::template::expression)
            {
                continue;
            }
            let (name, arg) = body.strip_prefix("include ")?.split_once(' ')?;
            if document.is_some()
                || !crate::template::expression(arg)
                || !(matches!(arg, "." | "$")
                    || arg.starts_with("(dict ") && arg.ends_with(')') && !arg.contains('|'))
            {
                return None;
            }
            let Include::Document(text) = self.includes.get(name)? else {
                return None;
            };
            document = Some(text);
        }
        if !src[previous..].trim().is_empty() {
            return None;
        }
        format_with(document?, config).ok()?;
        Some(Report {
            output: src.to_owned(),
            issue: None,
            skipped: false,
        })
    }

    fn project_include(&self, s: &str, indent: usize) -> Option<String> {
        let call = s.strip_prefix("{{- include ")?.strip_suffix(" }}")?;
        let (name, args) = call.split_once(' ')?;
        let shape = self.includes.get(name)?;
        if matches!(shape, Include::Silent) && matches!(args, "." | "$") {
            return Some("{{- /* validation */}}".to_owned());
        }
        let (scope, width) = args.split_once(" | indent ")?;
        if width.parse::<usize>().ok()? != indent
            || !(1..=128).contains(&indent)
            || !(scope == "."
                || scope == "$"
                || scope.starts_with(".Values.")
                    && scope
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"._".contains(&b)))
        {
            return None;
        }
        let projected = s.replace(" | indent ", " | nindent ");
        match shape {
            Include::Newline => Some(projected),
            Include::OptionalMappings => Some(["{{- if . }}", &projected, "{{- end }}"].join("\n")),
            _ => None,
        }
    }

    fn resolve(&self, src: &str, config: &Config) -> Option<Report> {
        let mut expanded = String::new();
        let mut originals = Vec::new();
        let actions = scan::scan(src).ok()?;
        let mut multi = actions.iter().filter(|a| a.text.contains('\n')).peekable();
        structure::blocks(&actions).ok()?;
        for (i, raw) in src.split_inclusive('\n').enumerate() {
            while multi
                .peek()
                .is_some_and(|a| a.line + a.text.matches('\n').count() <= i)
            {
                multi.next();
            }
            if multi.peek().is_some_and(|a| a.line <= i + 1) {
                originals.push((raw, 0));
                expanded.push_str(raw);
                continue;
            }
            let s = raw.trim_start_matches(' ');
            let indent = raw.len() - s.len();
            if let Some(name) = s
                .trim_end()
                .strip_prefix("{{- template ")
                .and_then(|s| s.strip_suffix(" . }}"))
            {
                let body = self.definitions.get(name)?.as_deref()?;
                if indent == 0
                    || indent > 128
                    || body.lines().any(|line| {
                        let text = line.trim_start();
                        !text.is_empty()
                            && !text.starts_with("{{- ")
                            && (line.len() - text.len() != indent
                                || (crate::mapping(text).is_none()
                                    && !text.starts_with("{{ include ")))
                    })
                {
                    return None;
                }
                originals.push((raw, body.lines().count()));
                expanded.push_str(&raw[..indent]);
                expanded.push_str(body);
                expanded.push_str(&raw[raw.trim_end().len()..]);

                if expanded.len() > src.len().saturating_add(256 * 1024) {
                    return None;
                }
            } else if let Some(replacement) = self.project_include(s.trim_end(), indent) {
                originals.push((raw, replacement.lines().count()));
                expanded.push_str(&raw[..indent]);
                expanded.push_str(&replacement);
                expanded.push_str(&raw[raw.trim_end().len()..]);
            } else {
                originals.push((raw, 0));
                expanded.push_str(raw);
            }
        }
        if expanded.len() > src.len().saturating_add(256 * 1024) {
            return None;
        }
        if !originals.iter().any(|&(_, n)| n > 0) {
            return None;
        }
        // Restore calls verbatim. Reject edits inside an expansion or any
        // change in line counts. No generated content reaches the caller.
        let formatted = format_with(&expanded, config).ok()?;
        let mut before = expanded.split_inclusive('\n');
        let mut after = formatted.split_inclusive('\n');
        let mut output = String::with_capacity(src.len());
        for (raw, count) in originals {
            if count == 0 {
                if before.next()? != raw {
                    return None;
                }
                output.push_str(after.next()?);
            } else {
                for _ in 0..count {
                    if before.next()? != after.next()? {
                        return None;
                    }
                }
                output.push_str(raw);
            }
        }
        if before.next().is_some() || after.next().is_some() {
            return None;
        }
        Some(Report {
            output,
            skipped: false,
            issue: None,
        })
    }
}

enum Include {
    Unknown,
    Silent,
    Newline,
    OptionalMappings,
    Document(String),
}

fn shape(src: &str, actions: &[scan::Action], body: &str) -> Include {
    let start = &actions[0];
    let end = actions.last().unwrap();
    // Validation-only definitions either fail or emit no bytes. Every literal
    // gap (including leading/trailing newlines) must be trimmed away.
    if actions.windows(2).all(|w| {
        let gap = &src[w[0].offset + w[0].text.len()..w[1].offset];
        gap.is_empty() || (w[0].right || w[1].left) && gap.bytes().all(|b| b" \r\n\t".contains(&b))
    }) && actions[1..actions.len() - 1].iter().all(|a| {
        let s = a.body();
        s.starts_with("if ")
            || s.starts_with("with ")
            || s.starts_with("fail ")
            || s.starts_with("else if ")
            || matches!(s, "end" | "else")
            || s.starts_with("/*")
            || crate::template::binding(s)
    }) {
        return Include::Silent;
    }
    if body.lines().any(|s| s.starts_with("apiVersion: "))
        && body.lines().any(|s| s.starts_with("kind: "))
    {
        return Include::Document(body.trim_matches(['\r', '\n']).to_owned());
    }
    // An untrimmed newline followed by a literal mapping proves that an
    // indent call cannot join the preceding YAML line.
    if !start.right
        && body.starts_with(['\r', '\n'])
        && body.lines().nth(1).and_then(crate::mapping).is_some()
    {
        return Include::Newline;
    }
    // A two-arm guard can also guarantee a newline on every path.
    let inner = &actions[1..actions.len() - 1];
    if inner
        .first()
        .is_some_and(|a| a.body().starts_with("if ") && body.trim_start().starts_with(a.text))
        && inner.last().is_some_and(|a| a.body() == "end")
        && inner.iter().filter(|a| a.body() == "else").count() == 1
        && inner.iter().filter(|a| a.body() == "end").count() == 1
        && !inner.iter().any(|a| a.body().starts_with("else if "))
        && inner
            .windows(2)
            .filter(|w| w[0].body().starts_with("if ") || w[0].body() == "else")
            .all(|w| {
                let gap = &src[w[0].offset + w[0].text.len()..w[1].offset];
                !w[0].right
                    && gap.starts_with(['\n', '\r'])
                    && (!w[1].left || !gap.trim().is_empty())
            })
    {
        return Include::Newline;
    }
    // A series of independent with blocks, each starting with a newline
    // and emitting exactly one scalar mapping. Empty and populated projections
    // cover the two possible incoming YAML stack transitions.
    let lines: Vec<_> = body.trim().lines().collect();
    if end.left
        && !lines.is_empty()
        && lines.len().is_multiple_of(3)
        && lines.as_chunks::<3>().0.iter().all(|[open, entry, close]| {
            open.strip_prefix("{{- with .")
                .and_then(|s| s.strip_suffix(" }}"))
                .is_some_and(|v| {
                    !v.is_empty() && v.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
                })
                && matches!(crate::mapping(entry), Some((_, "{{ . }}")))
                && *close == "{{- end }}"
        })
    {
        return Include::OptionalMappings;
    }
    Include::Unknown
}
