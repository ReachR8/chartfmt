use super::{Line, inline, projection};
use std::collections::BTreeSet;
type Result<T> = std::result::Result<T, &'static str>;
#[derive(Clone, Default, Ord, PartialOrd, Eq, PartialEq)]
struct State {
    stack: Vec<(usize, char)>,
    open: bool,
}
type States = BTreeSet<State>;

impl State {
    fn accept(&mut self, line: &str) -> Result<()> {
        let body = line.trim_start();
        if body.is_empty() || body.starts_with('#') {
            return Ok(());
        }
        if line == "---" {
            *self = Self::default();
            return Ok(());
        }
        let col = line.len() - body.len();
        let seq = body == "-" || body.starts_with("- ");
        if matches!(body, "{}" | "[]") {
            if !self.open || self.stack.last().is_none_or(|(c, _)| *c >= col) {
                return Err("flow collection without parent");
            }
            self.open = false;
            return Ok(());
        }
        let kind = if seq {
            's'
        } else if body == "\0" {
            '?'
        } else {
            'm'
        };
        let mut popped = false;
        while let Some(&(c, k)) = self.stack.last() {
            if c > col
                || c == col
                    && k != 'm'
                    && kind == 'm'
                    && self.stack.iter().rev().nth(1) == Some(&(col, 'm'))
            {
                self.stack.pop();
                popped = true;
            } else {
                break;
            }
        }
        match self.stack.last_mut() {
            None if popped => return Err("dedent"),
            None => self.stack.push((col, kind)),
            Some((c, k)) if *c == col => {
                if *k == 'm' && self.open && !popped && kind != 'm' {
                    self.stack.push((col, kind))
                } else if *k == '?' {
                    *k = kind
                } else if kind != '?' && *k != kind {
                    return Err("mixed collections");
                }
            }
            _ if self.open && !popped => self.stack.push((col, kind)),
            _ => return Err("unexpected child"),
        }
        self.open = false;
        if body == "\0" {
            return Ok(());
        }
        let text = if seq { body[1..].trim_start() } else { body };
        if let Some((_, v)) = crate::mapping(text) {
            if seq {
                self.stack.push((line.len() - text.len(), 'm'))
            }
            if v.starts_with(['|', '>', '&', '!', '*']) {
                return Err("complex scalar");
            }
            self.open = v.is_empty() || v.starts_with('#');
        } else if seq {
            self.open = text.is_empty()
        } else {
            return Err("continuation");
        }
        if self.stack.len() > 128 {
            return Err("depth");
        }
        Ok(())
    }
}

// A loop containing only assignments and conditionals cannot introduce a YAML node.
fn silent_range(lines: &[(Line, &str)]) -> bool {
    let mut depth = 0;
    for (kind, s) in lines {
        match kind {
            Line::If => depth += 1,
            Line::End if depth == 0 => return true,
            Line::End => depth -= 1,
            Line::Else if depth > 0 => {}
            Line::Comment => {}
            Line::Yaml if s.trim().is_empty() => {}
            _ => return false,
        }
    }
    false
}

// An outer loop producing only a nested list loop may have local
// assignments first. The inner loop still has to pass the usual shape check.
fn nested_range(lines: &[(Line, &str)]) -> bool {
    let mut depth = 0;
    let mut nested = false;
    for (kind, s) in lines {
        match kind {
            Line::End if depth == 0 => return nested,
            Line::Comment => {}
            Line::Yaml if s.trim().is_empty() => {}
            Line::If if !nested => depth += 1,
            Line::End => depth -= 1,
            Line::Range if depth == 0 && !nested => {
                depth = 1;
                nested = true;
            }
            Line::Range | Line::If if nested && depth > 0 => depth += 1,
            _ if nested && depth > 0 => {}
            _ => return false,
        }
    }
    false
}

pub(super) fn check<'a>(lines: &[(Line, &'a str)], at: &mut &'a str) -> Result<Vec<String>> {
    let mut current = States::from([State::default()]);
    let mut frames = Vec::new();
    let mut budget = 100_000usize;

    let mut i = 0;
    while i < lines.len() {
        let (k, s) = lines[i];
        *at = s;
        i += 1;
        budget = budget.checked_sub(current.len() + 1).ok_or("budget")?;
        if current.len() > 2048 || frames.len() > 128 {
            return Err("budget");
        }
        let mut choices = Vec::new();
        match k {
            Line::If | Line::Range => {
                let range = matches!(k, Line::Range);
                if range && !silent_range(&lines[i..]) && !nested_range(&lines[i..]) {
                    let entry = lines[i..]
                        .iter()
                        .find(|(k, s)| {
                            !matches!(k, Line::Comment | Line::If)
                                && !s.trim().is_empty()
                                && !s.trim_start().starts_with('#')
                        })
                        .ok_or("range")?;
                    if matches!(entry.0, Line::End)
                        && lines[i..]
                            .iter()
                            .take_while(|(k, _)| !matches!(k, Line::End))
                            .all(|(k, s)| matches!(k, Line::Comment) || s.trim().is_empty())
                    {
                    } else if !entry.1.trim_start().starts_with("- ")
                        && entry.1 != "---"
                        && !matches!(
                            entry.0,
                            Line::MapEntry | Line::MapKey | Line::Helper(_) | Line::PrintedEntry(_)
                        )
                    {
                        return Err("range shape");
                    }
                }
                frames.push((current.clone(), range, i, false, false));
                continue;
            }
            Line::Else => {
                let (_, range, start, seen, repeated) = frames.last().ok_or("else")?;
                if *seen {
                    return Err("else");
                }
                if *range && !*repeated {
                    // Save the one-item result and replay the body from that
                    // state. Only the entry states can reach the empty arm.
                    i = *start;
                    frames.push((current.clone(), true, i, false, true));
                    continue;
                }
                if *range {
                    let (once, ..) = frames.pop().ok_or("else")?;
                    current.extend(once);
                }
                let (saved, range, _, seen, _) = frames.last_mut().ok_or("else")?;
                *range = false;
                *seen = true;
                std::mem::swap(saved, &mut current);
                continue;
            }
            Line::End => {
                let (mut saved, range, start, seen, repeated) = frames.pop().ok_or("end")?;
                if range && !repeated {
                    saved.extend(current.iter().cloned());
                    frames.push((saved, range, start, seen, true));
                    i = start;
                } else {
                    current.extend(saved)
                }
                continue;
            }
            Line::Comment => continue,
            Line::Yaml | Line::Dynamic => {
                if i >= 5
                    && matches!(lines[i - 2].0, Line::If)
                    && matches!(lines[i - 3].0, Line::End)
                    && matches!(lines[i - 5].0, Line::If)
                    && lines[i - 4].1 == s
                    && crate::mapping(s.trim_start()).is_some()
                {
                    return Err("duplicate optional entry");
                }
                let body = s.trim_start();
                let block_value = body
                    .strip_prefix("- ")
                    .or_else(|| crate::mapping(body).map(|(_, v)| v));
                if matches!(k, Line::Yaml)
                    && matches!(block_value, Some("|" | "|-" | "|+" | ">" | ">-" | ">+"))
                {
                    let col = s.len() - s.trim_start().len();
                    let mut block = String::from(s);
                    while let Some(&(Line::Yaml, next)) = lines.get(i) {
                        if !next.trim().is_empty() && next.len() - next.trim_start().len() <= col {
                            break;
                        }
                        block.push('\n');
                        block.push_str(next);
                        i += 1;
                    }
                    crate::validate(&block)?;
                    let header = &s[..s.len() - block_value.unwrap().len()];
                    choices.push(format!("{header}chartfmt_scalar"));
                } else if s.trim_start().starts_with("- {{ toYaml ")
                    && s.contains("| nindent ")
                    && s.ends_with("| trim }}")
                {
                    choices.push(format!(
                        "{}- chartfmt_item: value",
                        &s[..s.len() - s.trim_start().len()]
                    ))
                } else {
                    choices.push(projection(k, s)?)
                }
            }
            Line::Helper(n) => choices.push(format!("{}\0", " ".repeat(n))),
            Line::JoinedIndent(n)
                if current
                    .iter()
                    .all(|st| !st.open && st.stack.last() == Some(&(n, 'm'))) =>
            {
                choices.extend([
                    String::new(),
                    format!("{}chartfmt_helper: value", " ".repeat(n)),
                ])
            }
            Line::MappingIndent(n) => choices.extend([
                String::new(),
                format!("{}chartfmt_helper: value", " ".repeat(n)),
            ]),
            Line::NestedIndent(n) => {
                choices.extend([String::new(), format!("{}\0", " ".repeat(n))])
            }
            Line::MapKey => choices.push(format!(
                "{}chartfmt_dynamic_key:",
                &s[..s.len() - s.trim_start().len()]
            )),
            Line::FieldEntry => choices.push(format!(
                "{}chartfmt_dynamic_key: value",
                " ".repeat(s.len() - s.trim_start().len())
            )),
            Line::MapEntry if frames.iter().any(|f| f.1) => choices.push(format!(
                "{}key: value",
                " ".repeat(s.len() - s.trim_start().len())
            )),
            Line::Inline(n) if n <= 6 => {
                for mask in 0..1 << n {
                    choices.push(inline(s, mask)?)
                }
            }
            _ => {
                return Err("unsupported");
            }
        }
        let mut next = States::new();
        for candidate in choices {
            for line in candidate.lines() {
                if !line.contains('\0') {
                    crate::validate(line)?;
                }
            }
            for state in &current {
                budget = budget.checked_sub(1).ok_or("budget")?;
                let mut state = state.clone();
                for line in candidate.lines() {
                    state.accept(line)?
                }
                next.insert(state);
                if next.len() > 2048 {
                    return Err("budget");
                }
            }
        }
        current = next;
    }
    if !frames.is_empty() {
        return Err("unclosed");
    }
    Ok(Vec::new())
}
