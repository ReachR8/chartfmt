//! Resolve only local, guarded mapping helpers. Never execute Go templates.
use crate::{Config, Report, analyze_with, format_with, scan, structure};
use std::collections::HashMap;

/// Named definitions from one chart's templates. Ambiguous names are unusable.
#[derive(Default)]
pub struct ChartHelpers {
    definitions: HashMap<String, Option<String>>,
    invalid: bool,
}

impl ChartHelpers {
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
            let body = src[open.offset + open.text.len()..close.offset].trim();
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
            || self.definitions.is_empty()
            || !src.contains("{{- template ")
            || !fallback
                .issue
                .is_some_and(|i| i.reason == "unsupported Helm action or whitespace trim")
        {
            return fallback;
        }
        self.resolve(src, config).unwrap_or(fallback)
    }

    fn resolve(&self, src: &str, config: &Config) -> Option<Report> {
        let mut expanded = String::new();
        let mut originals = Vec::new();
        for raw in src.split_inclusive('\n') {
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
            } else {
                originals.push((raw, 0));
                expanded.push_str(raw);
            }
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
