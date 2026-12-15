mod helpers;
mod report;
pub use report::{Report, analyze, analyze_with};
mod scan;
mod structure;
pub use structure::Diagnostic;
mod template;
use template::Line;
use yaml_rust2::parser::{Event, Parser};

type Result<T> = std::result::Result<T, &'static str>;

fn validate(src: &str) -> Result<()> {
    let mut parser = Parser::new_from_str(src);
    loop {
        if parser
            .next_token()
            .map_err(|_| "invalid or unsupported YAML")?
            .0
            == Event::StreamEnd
        {
            return Ok(());
        }
    }
}

fn events(src: &str) -> Result<Vec<Event>> {
    let mut parser = Parser::new_from_str(src);
    let mut result = Vec::new();
    loop {
        let (event, _) = parser
            .next_token()
            .map_err(|_| "invalid or unsupported YAML")?;
        if event == Event::StreamEnd {
            return Ok(result);
        }
        result.push(event);
    }
}

fn mapping(s: &str) -> Option<(&str, &str)> {
    if s.starts_with(['\'', '"']) {
        let quote = s.as_bytes()[0];
        let mut i = 1;
        while i < s.len() {
            let c = s.as_bytes()[i];
            i += 1;
            if c == b'\\' && quote == b'"' {
                i += 1;
                continue;
            }
            if c == quote {
                if c == b'\'' && s.as_bytes().get(i) == Some(&c) {
                    i += 1;
                    continue;
                }
                let value = s[i..].trim_start_matches(' ').strip_prefix(':')?;
                return (value.is_empty() || value.starts_with(' '))
                    .then_some((&s[..i], value.trim_start_matches(' ')));
            }
        }
        return None;
    }
    let (key, value) = s.split_once(':')?;
    if !value.is_empty() && !value.starts_with(' ') {
        return None;
    }
    let key = key.trim_end_matches(' ');
    if key == "<<" && value.trim_start().starts_with('*') {
        return Some((key, value.trim_start()));
    }
    if key.is_empty()
        || !key
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"-_./".contains(&c))
    {
        return None;
    }
    Some((key, value.trim_start_matches(' ')))
}

fn scalar(s: &str) -> Result<()> {
    if (s.starts_with('{') && s.contains('}')) || (s.starts_with('[') && s.contains(']')) {
        return Ok(());
    }
    if s.starts_with(['|', '>']) {
        return Ok(());
    }
    if s.strip_prefix(['&', '*']).is_some_and(|name| {
        !name.is_empty()
            && name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
    }) {
        return Ok(());
    }
    if s.starts_with(['!', '&', '*', '[', '{', '%', '?']) {
        return Err("complex YAML value");
    }
    if s.starts_with(['\'', '"']) && !s[1..].contains(s.as_bytes()[0] as char) {
        return Err("multiline quoted value");
    }
    Ok(())
}

/// Return the complete original file on the caller's skip path. No partial edits.
pub fn format(src: &str) -> Result<String> {
    format_with(src, &Config::default())
}

#[derive(Clone, Copy, Debug)]
pub struct Config {
    indent: usize,
    helper_indent: usize,
    pub partial_writes: bool,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            indent: 2,
            helper_indent: 2,
            partial_writes: true,
        }
    }
}
impl Config {
    pub fn parse(json: &str) -> std::result::Result<Self, String> {
        let value: serde_json::Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
        let mut config = Self::default();
        for (key, v) in value.as_object().ok_or("expected JSON object")? {
            let width = || {
                v.as_u64()
                    .filter(|n| (1..=8).contains(n))
                    .map(|n| n as usize)
                    .ok_or_else(|| format!("{key} must be an integer from 1 to 8"))
            };
            match key.as_str() {
                "indent_size" => config.indent = width()?,
                "helper_indent_size" => config.helper_indent = width()?,
                "partial_writes" => {
                    config.partial_writes = v.as_bool().ok_or("partial_writes must be boolean")?
                }
                _ => return Err(format!("unknown option {key}")),
            }
        }
        Ok(config)
    }
}
/// Analyze an underscore-prefixed .tpl discovered under a chart's templates directory.
pub fn analyze_chart_helper(src: &str, config: &Config) -> Report {
    if !src.contains(['\t', '\0'])
        && !src.replace("\r\n", "").contains('\r')
        && let Ok(actions) = scan::scan(src)
        && let Ok(blocks) = structure::blocks(&actions)
    {
        let mut line = None;
        if let Ok(Some(output)) = helpers::definitions(
            src,
            &actions,
            &blocks,
            config.helper_indent,
            Some(&mut line),
        ) {
            return Report {
                output,
                skipped: false,
                issue: line.map(|line| Diagnostic {
                    line,
                    reason: "literal text preserved outside helper definitions",
                }),
            };
        }
    }
    analyze_with(src, config)
}

pub fn format_with(src: &str, config: &Config) -> Result<String> {
    if src.contains('\t') || src.replace("\r\n", "").contains('\r') {
        return Err("tabs or unsupported line endings");
    }
    if src.contains('\0') {
        return Err("invalid or unsupported YAML");
    }
    let actions = scan::scan(src)?;
    let blocks = structure::blocks(&actions).map_err(|e| e.reason)?;
    // Example templates in values files often occur only in comments.
    // Hide delimiters during layout, then restore every comment verbatim.
    if !actions.is_empty()
        && src
            .lines()
            .filter(|s| s.contains("{{"))
            .all(|s| s.trim_start().starts_with('#'))
        && actions.iter().all(|a| !a.text.contains('\n'))
    {
        let masked = src.replace("{{", "__");
        let formatted = format_with(&masked, config)?;
        let mut output = String::new();
        for (before, after) in src
            .split_inclusive('\n')
            .zip(formatted.split_inclusive('\n'))
        {
            output.push_str(if before.trim_start().starts_with('#') {
                before
            } else {
                after
            });
        }
        if events(src)? != events(&output)? {
            return Err("YAML structure or scalar changed");
        }
        return Ok(output);
    }
    if let Some(out) = helpers::definitions(src, &actions, &blocks, config.helper_indent, None)? {
        return Ok(out);
    }
    if actions.iter().any(|a| a.text.contains('\n')) {
        return multiline(src, &actions, config);
    }
    if !actions.is_empty()
        && (src.contains(": |") || src.contains("- |") || src.contains(": ["))
        && let Some(result) = protected_regions(src, config)?
    {
        return Ok(result);
    }
    if actions.iter().any(|a| a.right) && trim_issue(src)?.is_some() {
        return Err("right trim can join YAML lines");
    }
    let templated = !actions.is_empty();
    let fixed_columns = templated
        && !(actions
            .iter()
            .all(|a| !a.left && !a.right && a.body().ends_with("| quote"))
            && src
                .lines()
                .all(|line| matches!(template::classify(line), Ok(Line::Yaml))))
        || src.lines().any(|line| {
            let s = line.trim_start_matches(' ');
            let body = s.strip_prefix("- ").unwrap_or(s).trim_start_matches(' ');
            mapping(body)
                .map_or(body, |(_, v)| v)
                .starts_with(['|', '>'])
        });
    let mut quoted = None;
    let mut plain = None;
    let mut block = None;
    let mut out = String::with_capacity(src.len());
    let mut columns: Vec<(usize, bool)> = Vec::new();
    for raw in src.split_inclusive('\n') {
        let line = raw.trim_end_matches(['\r', '\n']);
        let ending = &raw[line.len()..];
        let content = line.trim_start_matches(' ');
        let col = line.len() - content.len();
        if let Some(base) = quoted {
            if line.contains("{{") || (!content.is_empty() && col <= base) {
                return Err("multiline quoted value");
            }
            if content.contains('\'') {
                if !content.ends_with('\'') || content.matches('\'').count() != 1 {
                    return Err("multiline quoted value");
                }
                quoted = None;
            }
            out.push_str(raw);
            continue;
        }
        // Preserve wrapped plain text verbatim. The parser still checks
        // folding and the complete scalar on both sides of an edit.
        if plain.is_some_and(|base| col > base)
            && (content
                .starts_with(|c: char| c.is_alphanumeric() || matches!(c, '(' | '"' | '\'' | '`'))
                || content.starts_with("--"))
            && !content.contains("{{")
            && mapping(content).is_none()
        {
            out.push_str(raw);
            continue;
        }
        plain = None;
        if block.is_some_and(|base| content.is_empty() || col > base) {
            if line.contains("{{")
                && !matches!(
                    template::classify(line),
                    Ok(Line::Dynamic
                        | Line::If
                        | Line::Else
                        | Line::End
                        | Line::Helper(_)
                        | Line::Comment)
                )
            {
                return Err("action in block scalar");
            }
            out.push_str(raw);
            continue;
        }
        block = None;
        let kind = template::classify(line)?;
        if matches!(kind, Line::Dynamic) && !content.starts_with("- ") && mapping(content).is_none()
        {
            return Err("action outside a mapping value");
        }
        if matches!(kind, Line::BlockKey) {
            block = Some(col);
        }
        if !matches!(kind, Line::Yaml) {
            out.push_str(raw);
            continue;
        }
        if content.starts_with('#') || content.is_empty() || matches!(content, "---" | "...") {
            if line.contains("{{") {
                return Err("action outside a mapping value");
            }
            if content == "---" || content == "..." {
                columns.clear();
            }
            out.push_str(raw);
            continue;
        }
        // Only move columns when there is no generated structure.
        let item = content
            .strip_prefix("- ")
            .or_else(|| (content == "-").then_some(""));
        // A dash can start a child sequence at the same column as its key.
        let position = (col, item.is_some());
        while columns.last().is_some_and(|&c| c >= position) {
            columns.pop();
        }
        let indent = if fixed_columns {
            col
        } else {
            columns.len() * config.indent
        };
        columns.push(position);
        if columns.len() > 128 {
            return Err("deep nesting");
        }
        out.push_str(&" ".repeat(indent));
        let mut body = content;
        if let Some(rest) = item {
            body = rest.trim_start_matches(' ');
            out.push('-');
            if fixed_columns && !body.is_empty() {
                out.push_str(&content[1..content.len() - body.len()]);
            } else if !body.is_empty() {
                out.push(' ')
            }
            if mapping(body).is_some() {
                columns.push((line.len() - body.len(), false))
            }
        }
        if let Some((key, value)) = mapping(body) {
            if line.contains("{{") {
                if !value.starts_with("{{") {
                    return Err("embedded template expression");
                }
            } else {
                if value.starts_with(['|', '>']) {
                    block = Some(line.len() - body.len());
                }
                if value.starts_with(|c: char| c.is_alphanumeric()) && !value.contains(" #") {
                    plain = Some(line.len() - body.len());
                }
                if value.starts_with('\'') && value.matches('\'').count() == 1 {
                    quoted = Some(col)
                } else {
                    scalar(value)?
                }
            }
            out.push_str(key);
            out.push(':');
            if !value.is_empty() {
                out.push(' ');
                out.push_str(value)
            }
        } else if item.is_none() && matches!(body, "|" | "|-" | "|+" | ">" | ">-" | ">+") {
            block = Some(col);
            out.push_str(body);
        } else if matches!(body, "{}" | "[]") {
            out.push_str(body);
        } else if item.is_some() && !line.contains("{{") {
            if body.starts_with(['|', '>']) {
                block = Some(col);
            }
            scalar(body)?;
            out.push_str(body)
        } else {
            return Err("unsupported YAML line or continuation");
        }
        out.push_str(ending);
    }
    if quoted.is_some() {
        return Err("multiline quoted value");
    }
    if out == src {
        if templated {
            template::variants(src, true)?;
        } else {
            validate(src)?
        }
        return Ok(out);
    }
    if templated {
        if !actions
            .iter()
            .map(|a| a.text)
            .eq(scan::scan(&out)?.iter().map(|a| a.text))
        {
            return Err("template actions changed");
        }
        let original = match template::variants(src, false) {
            Err("too many reachable branches") if simple_spacing_only(src, &out)? => {
                template::variants(src, true)?;
                template::variants(&out, true)?;
                return Ok(out);
            }
            result => result?,
        };
        let formatted = template::variants(&out, false)?;
        if original.len() != formatted.len() {
            return Err("branch count changed");
        }
        for (before, after) in original.iter().zip(formatted) {
            if events(before)? != events(&after)? {
                return Err("YAML differs in a template branch");
            }
        }
    } else if events(src)? != events(&out)? {
        return Err("YAML structure or scalar changed");
    }
    Ok(out)
}

// Collapse newlines only in the analysis copy, then splice original action
// bytes back by token position. Literal backtick strings stay opaque.
fn multiline(src: &str, actions: &[scan::Action], config: &Config) -> Result<String> {
    let flat = flatten(src, actions)?;
    let formatted = format_with(&flat, config)?;
    let tokens = scan::scan(&formatted)?;
    if actions.len() != tokens.len() {
        return Err("multiline action count changed");
    }
    let mut out = String::with_capacity(formatted.len());
    let mut at = 0;
    for (a, b) in actions.iter().zip(tokens) {
        if a.text.replace(['\r', '\n'], " ") != b.text || a.left != b.left || a.right != b.right {
            return Err("multiline action changed");
        }
        out.push_str(&formatted[at..b.offset]);
        out.push_str(a.text);
        at = b.offset + b.text.len();
    }
    out.push_str(&formatted[at..]);
    Ok(out)
}

// A literal scalar can contain its own template program (for example Redis ACLs).
// Keep its bytes out of the YAML branch model only when controls are self-contained.
fn protected_regions(src: &str, config: &Config) -> Result<Option<String>> {
    let lines: Vec<_> = src.split_inclusive('\n').collect();
    let mut masked = String::new();
    let mut protected = vec![false; lines.len()];
    let mut i = 0;
    while i < lines.len() {
        let header = lines[i].trim_end();
        if let Some((_, value)) = mapping(header.trim_start())
            && let Some(first) = value.strip_prefix('[')
            && first.starts_with('"')
            && first.ends_with('"')
            && let Some(end) = template::flow_end(&lines, i, first)?
        {
            protected[i..=end].fill(true);
            masked.push_str(&header[..header.len() - value.len()]);
            masked.push_str("[]");
            for raw in &lines[i..=end] {
                masked.push_str(&raw[raw.trim_end_matches(['\r', '\n']).len()..]);
            }
            i = end + 1;
            continue;
        }
        masked.push_str(lines[i]);
        i += 1;
        let literal = if header.contains("{{") {
            matches!(template::classify(header), Ok(Line::BlockKey))
        } else {
            matches!(header.trim_start(), "- |" | "- |-" | "- |+")
                || matches!(mapping(header.trim_start()), Some((_, "|" | "|-" | "|+")))
        };
        if !literal {
            continue;
        }
        let col = header.len() - header.trim_start().len();
        let start = i;
        let mut open = Vec::new();
        let mut outdented = false;
        while i < lines.len() {
            let text = lines[i].trim();
            let indent = lines[i].len() - lines[i].trim_start().len();
            if !text.is_empty() && indent <= col {
                // Some scripts place their non-emitting control lines at column zero.
                // Never consume a sibling action at the header's own indentation.
                if indent >= col || !text.starts_with("{{- ") {
                    break;
                }
                let controls = scan::scan(text)?;
                let [control] = controls.as_slice() else {
                    break;
                };
                if control.text != text {
                    break;
                }
                match control.body().split_whitespace().next() {
                    Some("if" | "range" | "with") => open.push(i),
                    Some("else") if !open.is_empty() => (),
                    Some("end") if !open.is_empty() => {
                        open.pop();
                    }
                    _ => break,
                }
                outdented = true;
            }
            i += 1;
        }
        // An unclosed guard belongs to the surrounding YAML, not the scalar.
        if let Some(first) = open.first() {
            i = *first;
        }
        let body = lines[start..i].concat();
        let tokens = scan::scan(&body)?;
        if !tokens.is_empty()
            && structure::blocks(&tokens).is_ok()
            && tokens.iter().all(|a| {
                // A right trim must stay inside the scalar, meet a matching
                // left trim or stop at EOF.
                let confined = !a.left
                    && a.column > col
                    && !body[a.offset + a.text.len()..].trim_start().is_empty();
                let next = body[a.offset + a.text.len()..].trim_start();
                let paired = next.starts_with("{{- ")
                    || (next.is_empty()
                        && lines
                            .get(i)
                            .is_none_or(|l| l.trim_start().starts_with("{{- end")));
                (!a.right || confined || paired) && template::literal_action(a.body(), col)
            })
            && (outdented
                || lines[start..i].iter().any(|s| {
                    s.contains("{{")
                        && (!s.trim_start().starts_with("{{") || s.matches("{{").count() > 1)
                }))
        {
            protected[start..i].fill(true);
            for line in &lines[start..i] {
                if outdented
                    && line.trim_start().starts_with("{{- ")
                    && line.len() - line.trim_start().len() < col
                {
                    masked.push_str(&line[line.trim_end().len()..]);
                } else {
                    masked.push_str(&line.replace("{{", "__"));
                }
            }
        } else {
            masked.push_str(&body);
        }
    }
    if !protected.contains(&true) {
        return Ok(None);
    }
    let formatted = format_with(&masked, config)?;
    if formatted.split_inclusive('\n').count() != lines.len() {
        return Err("literal scalar line count changed");
    }
    let mut out = String::new();
    for ((old, new), keep) in lines
        .iter()
        .zip(formatted.split_inclusive('\n'))
        .zip(protected)
    {
        if !keep && old.len() - old.trim_start().len() != new.len() - new.trim_start().len() {
            return Err("literal scalar indentation changed");
        }
        out.push_str(if keep { old } else { new });
    }
    Ok(Some(out))
}

// Restrict local edits to simple list entries, boolean values and the
// literal apiVersion/kind pair before any generated content.
// Require identical indentation, keys, scalar spelling and parser events.
fn simple_spacing_only(src: &str, out: &str) -> Result<bool> {
    if src.lines().count() != out.lines().count() {
        return Ok(false);
    }
    let mut lines = src.lines();
    let header = matches!((lines.next().and_then(mapping), lines.next().and_then(mapping)),
        (Some(("apiVersion",v)), Some(("kind",k))) if [v,k].iter().all(|s|!s.is_empty() && s.bytes().all(|c|c.is_ascii_alphanumeric() || b"._/-".contains(&c))));
    for (index, (before, after)) in src.lines().zip(out.lines()).enumerate() {
        if before == after {
            continue;
        }
        let content = before.trim_start();
        let entry = content.strip_prefix("- ").unwrap_or(content);
        let Some((key, value)) = mapping(entry) else {
            return Ok(false);
        };
        let in_header = header && index < 2;
        if (content == entry && !in_header && !matches!(value, "true" | "false"))
            || value.is_empty()
            || !value.bytes().all(|c| {
                c.is_ascii_alphanumeric() || b"._-".contains(&c) || (in_header && c == b'/')
            })
            || !key
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
            || after != format!("{}{key}: {value}", &before[..before.len() - entry.len()])
            || events(before)? != events(after)?
        {
            return Ok(false);
        }
    }
    Ok(true)
}

fn flatten(src: &str, actions: &[scan::Action]) -> Result<String> {
    let mut flat = String::with_capacity(src.len());
    let mut at = 0;
    for a in actions {
        flat.push_str(&src[at..a.offset]);
        if a.text.contains('\n') {
            if a.text.contains('`') && !a.body().starts_with("/*") {
                return Err("multiline template action");
            }
            flat.push_str(&a.text.replace(['\r', '\n'], " "));
        } else {
            flat.push_str(a.text)
        }
        at = a.offset + a.text.len();
    }
    flat.push_str(&src[at..]);
    Ok(flat)
}

fn trim_issue(src: &str) -> Result<Option<usize>> {
    // Allow file boundaries, trims confined to one inline value, and
    // contiguous actions whose intervening whitespace is already trimmed.
    let mut issue = None;
    let mut trailing = true;
    let mut next_nindent = false;
    let mut next_control = false;
    let mut next_left = false;
    let mut next_content_col = None;
    let leading = src
        .lines()
        .take_while(|s| {
            s.trim().is_empty()
                || matches!(
                    template::classify(s),
                    Ok(Line::If | Line::Comment | Line::End)
                )
        })
        .count();
    let root = src.lines().nth(leading).is_some_and(|s| {
        s == "---" || s.starts_with('#') || s.starts_with(|c: char| c.is_ascii_alphanumeric())
    });
    for (i, line) in src
        .lines()
        .enumerate()
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
    {
        let kind = template::classify(line)?;
        trailing &= line.trim().is_empty() || matches!(kind, Line::End);
        if scan::scan(line)?.iter().any(|a| a.right)
            && !(matches!(kind, Line::Inline(_))
                || next_left
                    && matches!(
                        kind,
                        Line::If
                            | Line::Range
                            | Line::Comment
                            | Line::Helper(_)
                            | Line::End
                            | Line::Else
                    )
                || matches!(kind, Line::If | Line::Else | Line::End | Line::Comment)
                    && !line.trim_start().starts_with("{{-")
                    && next_content_col == Some(line.len() - line.trim_start().len())
                || trailing
                || i < leading && root
                || next_control
                    && matches!(kind, Line::End | Line::If)
                    && !line.trim_start().starts_with("{{-")
                || next_nindent && matches!(kind, Line::Comment | Line::If))
        {
            issue = Some(i + 1);
        }
        next_content_col = (!line.trim().is_empty() && !line.trim_start().starts_with("{{"))
            .then_some(line.len() - line.trim_start().len());
        if !line.trim().is_empty() {
            next_left = line.trim_start().starts_with("{{- ");
        }
        next_control = matches!(kind, Line::If | Line::Range | Line::End | Line::Helper(_))
            && line.starts_with("{{ ");
        next_nindent = matches!(kind, Line::Helper(_)) && line.contains("| nindent ");
    }
    Ok(issue)
}
