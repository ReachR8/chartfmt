//! Standalone YAML comment directives. A protected line must still parse.
use crate::{Diagnostic, mapping, scan};

#[derive(Default)]
pub(super) struct Protection(Vec<bool>);

impl Protection {
    pub fn parse(src: &str) -> Result<Self, Diagnostic> {
        if !src.contains("# chartfmt-") {
            return Ok(Self::default());
        }
        let tokens = scan::scan(src).unwrap_or_default();
        let mut actions = tokens.iter().peekable();
        let mut scalar = None;
        let mut off = None;
        let mut ignore = None;
        let mut protected = vec![];
        let mut found = false;
        for (i, line) in src.lines().enumerate() {
            let number = i + 1;
            let content = line.trim_start();
            let col = line.len() - content.len();
            let mut keep = off.is_some() || ignore.take().is_some();
            while actions
                .peek()
                .is_some_and(|a| a.line + a.text.matches('\n').count() < number)
            {
                actions.next();
            }
            let inside = actions.peek().is_some_and(|a| a.line < number);
            if !inside && !content.is_empty() && scalar.is_none_or(|base| col <= base) {
                scalar = None;
                let body = content.strip_prefix("- ").unwrap_or(content).trim_start();
                let value = mapping(body).map_or(body, |(_, v)| v);
                if value.starts_with(['|', '>']) {
                    scalar = Some(col);
                }
                match content.trim_end() {
                    "# chartfmt-off" if off.is_none() => off = Some(number),
                    "# chartfmt-on" if off.is_some() => off = None,
                    "# chartfmt-ignore" => ignore = Some(number),
                    "# chartfmt-off" | "# chartfmt-on" => {
                        return Err(Diagnostic {
                            line: number,
                            reason: "unmatched chartfmt directive",
                        });
                    }
                    _ => {
                        protected.push(keep);
                        continue;
                    }
                }
                found = true;
                keep = true;
            }
            protected.push(keep);
        }
        if let Some(line) = off.or(ignore) {
            return Err(Diagnostic {
                line,
                reason: "unmatched chartfmt directive",
            });
        }
        Ok(if found {
            Self(protected)
        } else {
            Self::default()
        })
    }

    pub fn active(&self) -> bool {
        !self.0.is_empty()
    }
    pub fn restore(&self, src: &str, out: String) -> crate::Result<String> {
        if !self.active() {
            return Ok(out);
        }
        if self.0.len() != out.split_inclusive('\n').count() {
            return Err("protected line count changed");
        }
        let mut result = String::with_capacity(src.len());
        for ((old, new), keep) in src
            .split_inclusive('\n')
            .zip(out.split_inclusive('\n'))
            .zip(&self.0)
        {
            if !keep
                && old != new
                && old.len() - old.trim_start_matches(' ').len()
                    != new.len() - new.trim_start_matches(' ').len()
                && !old.trim_start().starts_with("{{-")
            {
                return Err("protected indentation changed");
            }
            result.push_str(if *keep { old } else { new });
        }
        Ok(result)
    }
}
