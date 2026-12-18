#[derive(Clone, Copy)]
pub enum Line {
    If,
    Range,
    Else,
    ElseIf,
    End,
    Comment,
    Helper(usize),
    JoinedIndent(usize),
    NestedIndent(usize),
    MappingIndent(usize),
    Yaml,
    Dynamic,
    Inline(usize),
    MapEntry,
    MapKey,
    IndentedKey(usize),
    PrintedEntry(usize),
    FieldEntry,
    BlockKey,
    TplDocument,
}

fn field(s: &str) -> bool {
    s.strip_prefix(".Values.").is_some_and(|path| {
        path.split('.').all(|part| {
            part.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
                && part.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        })
    })
}

fn helper_name(name: &str) -> bool {
    name.strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .is_some_and(|s| {
            !s.is_empty()
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        })
}

pub(super) fn expression(s: &str) -> bool {
    let mut depth = 0;
    let mut quoted = None;
    let mut escaped = false;
    let mut tokens = String::new();
    for c in s.chars() {
        if let Some(q) = quoted {
            if escaped {
                escaped = false
            } else if q != '`' && c == '\\' {
                escaped = true
            } else if c == q {
                quoted = None
            }
            continue;
        }
        match c {
            '"' | '`' => {
                quoted = Some(c);
                tokens.push_str(" true ")
            }
            '(' => {
                depth += 1;
                tokens.push(' ')
            }
            ')' => {
                if depth == 0 {
                    return false;
                }
                depth -= 1;
                tokens.push(' ')
            }
            '|' => tokens.push_str(" | "),
            _ => tokens.push(c),
        }
    }
    if quoted.is_some() || depth != 0 || tokens.trim().is_empty() {
        return false;
    }
    tokens.split('|').all(|part| {
        let mut words = part.split_whitespace().peekable();
        if words.peek().is_none() {
            return false;
        }
        words.all(|v| {
            matches!(
                v,
                "and"
                    | "or"
                    | "not"
                    | "eq"
                    | "ne"
                    | "gt"
                    | "lt"
                    | "ge"
                    | "le"
                    | "true"
                    | "false"
                    | "int"
                    | "int64"
                    | "add"
                    | "sub"
                    | "mul"
                    | "div"
                    | "mod"
                    | "floor"
                    | "float64"
                    | "add1"
                    | "pick"
                    | "default"
                    | "quote"
                    | "include"
                    | "lower"
                    | "upper"
                    | "required"
                    | "printf"
                    | "len"
                    | "hasKey"
                    | "index"
                    | "empty"
                    | "toString"
                    | "typeIs"
                    | "get"
                    | "regexMatch"
                    | "nil"
                    | "squote"
                    | "mustToJson"
                    | "lookup"
                    | "semverCompare"
                    | "append"
                    | "unset"
                    | "mustRegexFind"
                    | "regexFind"
                    | "base"
                    | "prepend"
                    | "fromJsonArray"
                    | "fromJson"
                    | "typeOf"
                    | "dateInZone"
                    | "now"
                    | "regexReplaceAll"
                    | "toYamlPretty"
                    | "trimAll"
                    | "splitList"
                    | "urlParse"
                    | "dig"
                    | "pluck"
                    | "first"
                    | "last"
                    | "sha1sum"
                    | "sha512sum"
                    | "b64dec"
                    | "mustMergeOverwrite"
                    | "trunc"
                    | "trimSuffix"
                    | "randAlphaNum"
                    | "mergeOverwrite"
                    | "deepCopy"
                    | "merge"
                    | "has"
                    | "hasPrefix"
                    | "hasSuffix"
                    | "contains"
                    | "replace"
                    | "coalesce"
                    | "tuple"
                    | "mustUniq"
                    | "uniq"
                    | "genCA"
                    | "genSignedCert"
                    | "join"
                    | "b64enc"
                    | "toPrettyJson"
                    | "values"
                    | "keys"
                    | "sortAlpha"
                    | "dict"
                    | "list"
                    | "trim"
                    | "trimPrefix"
                    | "omit"
                    | "kindIs"
                    | "kindOf"
                    | "set"
                    | "until"
                    | "concat"
                    | "ternary"
                    | "compact"
                    | "toJson"
                    | "toRawJson"
                    | "print"
                    | "sha256sum"
                    | "htpasswd"
                    | "toYaml"
                    | "fromYaml"
                    | "fromYamlArray"
                    | "split"
                    | "tpl"
                    | "nindent"
                    | "indent"
                    | "template"
            ) || v.parse::<i64>().is_ok()
                || v == "$"
                || field(v)
                || v.strip_prefix(['.', '$']).is_some_and(|p| {
                    p.bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"._".contains(&b))
                })
        })
    })
}
pub(super) fn binding(s: &str) -> bool {
    s.split_once(":=")
        .or_else(|| s.split_once(" = "))
        .is_some_and(|(vars, rhs)| {
            vars.split(',').all(|v| {
                v.trim().strip_prefix('$').is_some_and(|name| {
                    !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
                })
            }) && expression(rhs)
        })
}

fn scalar_action(s: &str) -> bool {
    if let Some(arg) = s
        .strip_prefix("template ")
        .and_then(|v| v.strip_suffix('.'))
        && helper_name(arg.trim_end())
    {
        return true;
    }
    if (s.starts_with("include ")
        && (s.contains("(list ")
            || s.contains("(dict ")
            || s.contains("( dict ")
            || s.contains("(print "))
        || s.starts_with("template ") && (s.contains("(tuple ") || s.contains("(dict "))
        || s == ". | quote"
        || s.starts_with("float64 ")
        || s.starts_with("int ")
        || s.starts_with("int64 ")
        || s.starts_with("include ") && s.split_whitespace().nth(2).is_some_and(field)
        || s.starts_with(".Release.") && s.ends_with("| quote")
        || s.starts_with("randAlphaNum ")
        || s.starts_with("coalesce ")
        || s.starts_with("sub ")
        || s.starts_with("mul ")
        || s.starts_with("(first ")
        || s.starts_with("(tpl ")
        || s.starts_with("(add ")
        || s.starts_with("add1 ")
        || s.starts_with("join ")
        || s.starts_with("lower ")
        || s.starts_with("upper ")
        || s.starts_with("b64enc ")
        || s.starts_with("or ")
        || s.starts_with("and ")
        || s.starts_with("required ")
        || s.starts_with("quote ")
        || s.starts_with("(lookup ")
        || s.starts_with("index ")
        || s.starts_with("ternary ")
        || s.starts_with("default ")
        || s.contains(" | ") && s.matches('|').count() > 1
        || s.starts_with("printf ")
        || s.starts_with("tpl ")
        || s.starts_with("$.")
        || s.starts_with('$') && s.contains(" | quote")
        || s.contains('|') && !s.ends_with("| quote"))
        && expression(s)
    {
        return true;
    }
    let parts = s.split_whitespace().collect::<Vec<_>>();
    match parts.as_slice() {
        ["include" | "template", name, "." | "$"] => helper_name(name),
        ["include" | "template", name, var]
            if key_variable(var).is_some() || var.starts_with("$.") && expression(var) =>
        {
            helper_name(name)
        }
        [p] => {
            *p == "."
                || p.strip_prefix(['.', '$']).is_some_and(|v| {
                    v.split('.').all(|s| {
                        !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
                    })
                })
        }
        _ => false,
    }
}
fn key_variable(name: &str) -> Option<&str> {
    let name = name.trim();
    let name = name.strip_prefix("print ").unwrap_or(name).trim();
    let var = name.strip_prefix('$')?;
    (!var.is_empty() && var.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')).then_some(name)
}

pub fn classify(line: &str) -> Result<Line, &'static str> {
    let Some((prefix, rest)) = line.split_once("{{") else {
        return Ok(Line::Yaml);
    };
    let actions = crate::scan::scan(line)?;
    if let [a] = actions.as_slice()
        && prefix.trim_start().starts_with('#')
        && !a.left
        && !a.right
        && a.body().strip_prefix('$').is_some_and(|name| {
            !name.is_empty() && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
        })
    {
        return Ok(Line::Comment);
    }
    if let [a] = actions.as_slice()
        && a.left
        && !a.right
        && prefix.trim().is_empty()
        && let Some((name, width)) = a.body().rsplit_once("| nindent ")
        && let Ok(width @ 1..=128) = width.parse::<usize>()
        && key_variable(name).is_some()
        && matches!(
            line[a.column + a.text.len()..].trim_end(),
            ":" | ": |" | ": |-" | ".json:" | ".yaml:"
        )
    {
        return Ok(Line::IndentedKey(width));
    }
    if let [_, .., value] = actions.as_slice()
        && prefix.trim_start() == "\""
        && line[value.column + value.text.len()..].trim_end() == "\""
        && actions.iter().all(|a| {
            !a.left
                && !a.right
                && (scalar_action(a.body())
                    || a.body().starts_with("(sub ") && expression(a.body()))
        })
    {
        let keys = &actions[..actions.len() - 1];
        let last = &keys[keys.len() - 1];
        let suffix = &line[last.column + last.text.len()..value.column];
        let literal = |s: &str| {
            s.bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c))
        };
        if suffix.strip_suffix("\": \"").is_some_and(literal)
            && keys
                .windows(2)
                .all(|pair| literal(&line[pair[0].column + pair[0].text.len()..pair[1].column]))
        {
            return Ok(Line::MapEntry);
        }
    }
    if let [a] = actions.as_slice()
        && prefix.trim().is_empty()
        && !a.right
        && line.trim() == a.text
    {
        let body = a.body();
        if a.left
            && !prefix.is_empty()
            && matches!(
                body,
                "tpl . $" | "tpl (toYaml .) $" | "tpl (. | toYaml | nindent 0) $"
            )
        {
            return Ok(Line::TplDocument);
        }
        if !a.left
            && prefix.is_empty()
            && body
                .strip_prefix("toYaml ")
                .is_some_and(|v| field(v) || v.strip_prefix('$').is_some_and(field))
        {
            return Ok(Line::Helper(0));
        }
        if a.left && matches!(body, "tpl (toYaml .) $ | nindent 0" | "tpl . $ | nindent 0") {
            return Ok(Line::TplDocument);
        }
        if !a.left && body.strip_suffix(" | toJson").is_some_and(field) {
            return Ok(Line::Helper(prefix.len()));
        }
    }
    if let [a] = actions.as_slice()
        && prefix.trim().is_empty()
        && !a.left
        && !a.right
    {
        let tail = line[a.column + a.text.len()..].trim_end();
        if prefix.is_empty()
            && tail.is_empty()
            && matches!(
                a.body(),
                "tpl . $" | "tpl (toYaml .) $" | "tpl (. | toYaml) $"
            )
        {
            return Ok(Line::TplDocument);
        }
        if tail == ":"
            && a.body().strip_prefix('$').is_some_and(|name| {
                !name.is_empty() && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
            })
        {
            return Ok(Line::MapKey);
        }
        if (field(a.body())
            || a.body().strip_prefix('$').is_some_and(|v| {
                v.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
                    && v.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
            }))
            && let Some((suffix, indicator)) = tail.split_once(": ")
            && matches!(suffix, "" | ".yaml" | ".json" | ".yml")
            && matches!(indicator, "|" | "|-" | "|+" | ">" | ">-" | ">+")
        {
            return Ok(Line::BlockKey);
        }
    }
    if let [key, value] = actions.as_slice()
        && key.left
        && !key.right
        && !value.left
        && !value.right
        && prefix.trim().is_empty()
        && key
            .body()
            .rsplit_once(" | nindent ")
            .is_some_and(|(name, n)| {
                name.starts_with('$')
                    && expression(name)
                    && n.parse::<usize>() == Ok(prefix.len())
                    && !prefix.is_empty()
            })
        && line[key.column + key.text.len()..value.column].trim() == ":"
        && line.ends_with(value.text)
        && value.body().ends_with("| quote")
        && expression(value.body())
    {
        return Ok(Line::MapEntry);
    }
    if let [key, value] = actions.as_slice()
        && !key.left
        && !key.right
        && !value.left
        && !value.right
        && prefix.trim().is_empty()
        && (field(key.body())
            || key
                .body()
                .strip_suffix(" | quote")
                .unwrap_or(key.body())
                .strip_prefix('$')
                .is_some_and(|v| {
                    !v.is_empty() && v.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
                }))
        && line[key.column + key.text.len()..value.column].trim() == ":"
        && line[value.column + value.text.len()..].trim().is_empty()
        && (value.body().ends_with("| quote")
            || value.body().ends_with("| squote")
            || value.body().ends_with("| b64enc")
            || value
                .body()
                .starts_with("include \"common.secrets.lookup\" "))
        && expression(value.body())
    {
        return Ok(if field(key.body()) {
            Line::FieldEntry
        } else {
            Line::MapEntry
        });
    }
    if let [a] = actions.as_slice()
        && !a.left
        && !a.right
        && (a.body().starts_with("include ") || a.body().starts_with("template "))
        && expression(a.body())
    {
        let suffix = &line[a.column + a.text.len()..];
        if prefix
            .trim_start()
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"./_-".contains(&b))
            && let Some((tail, value)) = suffix.split_once(": ")
            && tail
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"./_-".contains(&b))
        {
            if matches!(value, "|" | "|-" | ">" | ">-") {
                return Ok(Line::BlockKey);
            }
            if matches!(value, "\"true\"" | "\"false\"") {
                return Ok(Line::FieldEntry);
            }
        }
        if prefix.is_empty()
            && suffix.is_empty()
            && a.body().ends_with("(dict \"value\" . \"context\" $)")
        {
            return Ok(Line::TplDocument);
        }
    }
    if let [a] = actions.as_slice()
        && a.left
        && !a.right
        && prefix.trim() == "-"
        && line.ends_with(a.text)
        && let Some((pipeline, width)) = a.body().rsplit_once("| nindent ")
        && pipeline.starts_with("toYaml ")
        && expression(pipeline)
        && width
            .parse::<usize>()
            .is_ok_and(|n| n <= 128 && n > prefix.len() - prefix.trim_start().len())
    {
        return Ok(Line::Dynamic);
    }
    let content = line
        .trim_start()
        .strip_prefix("- ")
        .unwrap_or(line.trim_start())
        .trim_start();
    if line.trim_start().starts_with("- ")
        && actions.len() == 1
        && content.starts_with(actions[0].text)
        && !actions[0].left
        && !actions[0].right
        && expression(actions[0].body())
    {
        return Ok(Line::Dynamic);
    }
    if let [a] = actions.as_slice()
        && a.left
        && !a.right
        && prefix.trim_end().ends_with(':')
        && let Some((_, value)) = crate::mapping(content)
        && value == a.text
        && let Some((pipeline, width)) = a.body().rsplit_once("| nindent ")
        && expression(pipeline)
        && matches!(width.parse::<usize>(), Ok(1..=128))
    {
        return Ok(Line::Dynamic);
    }
    if let [a] = actions.as_slice()
        && !a.left
        && !a.right
        && crate::mapping(content).is_some_and(|(_, value)| value == a.text)
        && a.body().strip_prefix("toYaml ").is_some_and(field)
    {
        return Err("inline toYaml can emit a multiline collection");
    }
    if let Some((_, value)) = crate::mapping(content)
        && value.contains("{{")
        && !content[..content.len() - value.len()].contains("{{")
        && actions.iter().all(|a| {
            (!a.left
                || (value.starts_with('"')
                    && value.ends_with('"')
                    && a.column == content.len() - value.len() + 1 + line.len() - content.len()
                    && a.body().starts_with("include ")))
                && !a.right
                && scalar_action(a.body())
        })
        && (value.starts_with(actions[0].text)
            || value.split_once("{{").is_some_and(|(s, _)| {
                s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-_.:/".contains(&b))
            })
            || value.starts_with("http://")
            || value.starts_with("https://")
            || value.starts_with(['\'', '"', '[']) && value.ends_with(['\'', '"', ']']))
    {
        return Ok(Line::Dynamic);
    }
    if line.trim_start().starts_with("- \"{{- include ")
        && line.ends_with('"')
        && actions.iter().all(|a| {
            !a.right && scalar_action(a.body()) && (!a.left || a.offset == actions[0].offset)
        })
    {
        return Ok(Line::Dynamic);
    }
    if !prefix.trim().is_empty()
        && crate::mapping(content).is_none()
        && actions
            .iter()
            .all(|a| !a.left && !a.right && scalar_action(a.body()))
    {
        return Ok(Line::Dynamic);
    }
    if actions.len() > 1
        && (crate::mapping(content).is_some_and(|(_, v)| {
            v.contains("{{") && !content[..content.len() - v.len()].contains("{{")
        }) || line.trim_start().starts_with("- --")
            || (actions[0].body().starts_with("if ")
                && actions.last().is_some_and(|a| a.body() == "end")
                && line.trim_end().ends_with("}}")
                && line.contains(':')
                && !actions[0].left))
    {
        let tests = actions
            .iter()
            .filter(|a| {
                a.body().starts_with("if ")
                    || a.body().starts_with("with ")
                    || a.body().starts_with("else if ")
            })
            .count();
        if tests > 0 && tests <= 10 {
            crate::structure::blocks(&actions).map_err(|e| e.reason)?;
            inline(line, 0)?;
            return Ok(Line::Inline(tests));
        }
    }
    let [action] = actions.as_slice() else {
        return Err("multiple template actions on a line");
    };
    let body = &action.text[2..action.text.len() - 2 - 2 * usize::from(action.right)];
    let suffix = &rest[action.text.len() - 2..];
    if prefix.trim().is_empty() && suffix.trim().is_empty() {
        let action = body.strip_prefix("- ").unwrap_or(body).trim();
        if body.strip_prefix("- ").unwrap_or(body).starts_with("/*") && body.ends_with("*/") {
            return Ok(Line::Comment);
        }
        // required on a missing key of a literal empty dict always aborts.
        // A successful render cannot emit a scalar here.
        if let Some(message) = action
            .strip_prefix("required ")
            .and_then(|s| s.strip_suffix(" (index (dict) \".\")"))
            && message.starts_with('"')
            && message.ends_with('"')
            && message.matches('"').count() == 2
        {
            return Ok(Line::Comment);
        }
        if let Some(arg) = action.strip_prefix("fail ")
            && expression(arg)
        {
            return Ok(Line::Comment);
        }
        if let Some(rest) = action.strip_prefix("tpl (toYaml ")
            && !actions[0].left
            && !actions[0].right
            && prefix.is_empty()
            && let Some((path, tail)) = rest.split_once(" | indent ")
            && (field(path) || key_variable(path).is_some())
            && let Some((width, "." | "$")) = tail.split_once(") ")
            && let Ok(n @ 1..=128) = width.parse()
        {
            return Ok(Line::Helper(n));
        }
        if let Some(rest) = action.strip_prefix("tpl (toYaml ")
            && let Some((path, tail)) = rest.split_once("| nindent ")
            && expression(path)
            && let Some((width, scope)) = tail.split_once(") ")
            && scope.starts_with('$')
            && expression(scope)
            && let Ok(n @ 1..=128) = width.parse()
        {
            return Ok(Line::Helper(n));
        }
        let normalized = action
            .replace("|nindent ", "| nindent ")
            .replace("|indent ", "| indent ")
            .replace(".| ", ". | ");
        let words = normalized.split_ascii_whitespace().collect::<Vec<_>>();
        if let [func @ ("indent" | "nindent"), width] = words
            .get(words.len().saturating_sub(2)..)
            .unwrap_or_default()
        {
            let valid = match words.as_slice() {
                ["include", name, "." | "$", "|", _, _] => helper_name(name),
                ["toYaml", path, "|", _, _] => expression(path),
                [pipeline @ .., "|", _, _] => expression(&pipeline.join(" ")),
                _ => false,
            };
            if valid
                && action.starts_with("printf \"%s: %s\" ")
                && *func == "nindent"
                && matches!(width.parse::<usize>(), Ok(1..=128))
            {
                return Ok(Line::PrintedEntry(width.parse().unwrap()));
            }
            if valid
                && *func == "indent"
                && body.starts_with('-')
                && action.starts_with("include ")
                && let Ok(n @ 1..=128) = width.parse()
            {
                return Ok(Line::JoinedIndent(n));
            }
            if valid
                && (*func == "nindent" || prefix.is_empty() && !body.starts_with('-'))
                && let Ok(n @ 1..=128) = width.parse::<usize>()
            {
                return Ok(Line::Helper(n));
            }
            return Err("unsupported helper pipeline or indentation");
        }
        if let Some((control, field)) = crate::structure::compact_control(action)
            && expression(field)
        {
            return Ok(if control == "range" {
                Line::Range
            } else {
                Line::If
            });
        }
        if !actions[0].left
            && !actions[0].right
            && (matches!(words.as_slice(),["include" | "template", name, "." | "$"] if helper_name(name))
                || matches!(words.as_slice(),["include" | "template", name, var] if helper_name(name) && key_variable(var).is_some()))
            && prefix.len() <= 128
        {
            return Ok(Line::Helper(prefix.len()));
        }
        if binding(action) {
            return Ok(Line::Comment);
        }
        if action.strip_prefix("else if ").is_some_and(expression) {
            return Ok(Line::ElseIf);
        }
        if action
            .strip_prefix("range ")
            .is_some_and(|s| expression(s) || binding(s))
        {
            return Ok(Line::Range);
        }
        if action
            .strip_prefix("with ")
            .or_else(|| action.strip_prefix("if "))
            .is_some_and(|s| expression(s) || binding(s))
        {
            return Ok(Line::If);
        }
        if action == "else" {
            return Ok(Line::Else);
        }
        if action == "end" {
            return Ok(Line::End);
        }
    }
    if suffix.trim().is_empty()
        && prefix.ends_with(' ')
        && prefix.trim_end().ends_with(':')
        && body.trim().strip_suffix("| quote").is_some_and(|s| {
            matches!(s.split_ascii_whitespace().collect::<Vec<_>>().as_slice(),["include",name,"."|"$"] if helper_name(name)) || field(s.trim())
                || s.trim() == "."
                || s.trim().strip_prefix('.').is_some_and(|v| {
                    !v.is_empty() && v.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
                })
        })
    {
        return Ok(Line::Yaml);
    }
    Err("unsupported Helm action or whitespace trim")
}

fn projection(kind: Line, s: &str) -> Result<String, &'static str> {
    let mut out = String::new();
    append_projection(kind, s, &mut out)?;
    Ok(out)
}

fn append_projection(kind: Line, s: &str, out: &mut String) -> Result<(), &'static str> {
    match kind {
        Line::Dynamic => {
            // A trimmed, indented mapping can start a list item and have sibling keys.
            let text = s.trim_start();
            let col = s.len() - text.len();
            if let Some(width) = text
                .strip_prefix("- {{ . | toYaml | indent ")
                .and_then(|rest| rest.strip_suffix(" | trim }}"))
            {
                if col > 126 || width.parse::<usize>() != Ok(col + 2) {
                    return Err("list item indentation mismatch");
                }
                out.push_str(&s[..col]);
                out.push_str("- chartfmt_item: value\n");
                return Ok(());
            }
            if let Some((prefix, tail)) = s.split_once("{{")
                && let Some((_, width)) = tail.split_once("| nindent ")
                && let Some(n) = width
                    .strip_suffix("}}")
                    .and_then(|s| s.trim().parse::<usize>().ok())
                    .filter(|n| (1..=128).contains(n))
            {
                out.push_str(prefix);
                out.push('\n');
                out.push_str(&" ".repeat(n));
                out.push_str("\x00\n");
                return Ok(());
            }
            let mut at = 0;
            for a in crate::scan::scan(s)? {
                out.push_str(&s[at..a.column]);
                out.push_str("chartfmt_value");
                at = a.column + a.text.len();
            }
            out.push_str(&s[at..]);
            out.push('\n');
        }
        Line::Yaml => {
            if let Some((prefix, _)) = s.split_once("{{") {
                out.push_str(prefix);
                out.push_str("\"chartfmt-value\"");
            } else {
                out.push_str(s)
            }
            out.push('\n');
        }

        _ => unreachable!(),
    }
    Ok(())
}

fn fold_equivalent(lines: &mut Vec<(Line, &str)>) -> Result<(), &'static str> {
    let mut write = 0;
    let mut read = 0;
    while read < lines.len() {
        if let Some(
            [
                (Line::If, _),
                (a @ (Line::Yaml | Line::Dynamic), left),
                (Line::Else, _),
                (b @ (Line::Yaml | Line::Dynamic), right),
                (Line::End, _),
            ],
        ) = lines.get(read..read + 5)
            && projection(*a, left)? == projection(*b, right)?
        {
            lines[write] = lines[read + 1];
            read += 5;
        } else {
            lines[write] = lines[read];
            read += 1;
        }
        write += 1;
    }
    lines.truncate(write);
    Ok(())
}

// A parent guarded by "if or X Y" cannot be absent when an adjacent
// "with X" or 'if eq Y "nonempty"' child is present. For validation only,
// move the parent's end past those children. Never cross an unconditional
// else or an unrelated guard. The input text and action order stay intact.
fn group_guarded_children(lines: &mut [(Line, &str)]) {
    fn words(s: &str) -> Vec<&str> {
        s.trim()
            .strip_prefix("{{- ")
            .and_then(|s| s.strip_suffix("}}"))
            .unwrap_or_default()
            .split_ascii_whitespace()
            .collect()
    }
    for i in 0..lines.len().saturating_sub(3) {
        let [(Line::If, open), (Line::Yaml, key), (Line::End, _), ..] = &lines[i..] else {
            continue;
        };
        if !matches!(crate::mapping(key.trim_start()), Some((_, ""))) {
            continue;
        }
        let guard = words(open);
        let ["if", "or", fields @ ..] = guard.as_slice() else {
            continue;
        };
        if fields.len() < 2 || !fields.iter().all(|f| field(f)) {
            continue;
        }
        let implies_parent = |s: &str| match words(s).as_slice() {
            ["with" | "if", name] => fields.contains(name),
            ["if", "eq", name, value] | ["else", "if", "eq", name, value] => {
                fields.contains(name) && helper_name(value)
            }
            _ => false,
        };
        let mut end = i + 3;
        while let Some(&(Line::If, child)) = lines.get(end) {
            if !implies_parent(child) {
                break;
            }
            let mut depth = 0;
            let mut pos = end;
            // Bound lookahead independently of the input size.
            while pos < lines.len() && pos - i < 256 {
                let (kind, raw) = lines[pos];
                match kind {
                    Line::If | Line::Range => depth += 1,
                    Line::Else if !implies_parent(raw) => break,
                    Line::End => depth -= 1,
                    _ => {}
                }
                pos += 1;
                if depth == 0 {
                    break;
                }
            }
            if depth != 0 || pos == end {
                break;
            }
            end = pos;
        }
        if end > i + 3 {
            lines[i + 2..end].rotate_left(1);
        }
    }
}

mod states;
pub fn variants(src: &str, unchanged: bool) -> Result<Vec<String>, &'static str> {
    variants_at(src, unchanged, &mut "")
}

// Track the actual line that failed structural validation, even after folding
// equivalent branches. The borrowed slice still points into the original input.
pub(super) fn branch_location(src: &str) -> Option<usize> {
    let mut at = "";
    variants_at(src, true, &mut at).err()?;
    if at.is_empty() {
        return None;
    }
    let offset = (at.as_ptr() as usize).checked_sub(src.as_ptr() as usize)?;
    Some(src.get(..offset)?.bytes().filter(|&b| b == b'\n').count() + 1)
}
pub(super) fn source_conflict(src: &str) -> Option<usize> {
    let lines: Vec<_> = src
        .lines()
        .map(|s| classify(s).map(|k| (k, s)))
        .collect::<Result<_, _>>()
        .ok()?;
    competing_sources(&lines)
}

fn competing_sources(lines: &[(Line, &str)]) -> Option<usize> {
    fn guard(s: &str) -> Option<&str> {
        let action = s
            .trim()
            .strip_prefix("{{- if hasKey ")?
            .strip_suffix(" }}")?;
        let (var, key) = action.split_once(' ')?;
        (key_variable(var).is_some() && helper_name(key)).then_some(var)
    }
    lines.windows(8).position(|window|{
        matches!(window,[(Line::IndentedKey(_),_),(Line::If,a),(Line::Yaml,header),(Line::Helper(_),_),(Line::End,_),(Line::If,b),(Line::Helper(_),_),(Line::End,_)]
            if matches!(header.trim(),"|-"|"|"|"|+"|">"|">-"|">+") && guard(a).is_some() && guard(a)==guard(b))
    }).map(|i|i+6)
}

enum Flag<'a> {
    Set(&'a str, bool),
    Test(&'a str),
}
// Recognize a single declaration followed by monotone updates in a range.
// Unknown writes or shadowed bindings keep the normal independent branches.
fn boolean_guards<'a>(lines: &[(Line, &'a str)]) -> std::collections::HashMap<&'a str, Flag<'a>> {
    use std::collections::HashMap;
    let mut result = HashMap::new();
    let body = |s: &'a str| {
        s.trim()
            .strip_prefix("{{- ")
            .and_then(|s| s.strip_suffix(" }}"))
            .unwrap_or("")
    };
    let mut budget = 100_000usize;
    for &(kind, s) in lines {
        if !matches!(kind, Line::Comment) {
            continue;
        }
        let Some(var) = body(s).strip_suffix(" := false").and_then(key_variable) else {
            continue;
        };
        let Some(left) = budget.checked_sub(lines.len()) else {
            break;
        };
        budget = left;
        let update = format!("{var} = true");
        let test = format!("if not {var}");
        let mut assignments = Vec::new();
        let mut tests = Vec::new();
        let mut declared = false;
        let mut valid = true;
        for &(k, line) in lines {
            if !line.contains(var) {
                continue;
            }
            let action = body(line);
            if line == s && !declared {
                declared = true;
            } else if declared && action == update && matches!(k, Line::Comment) {
                assignments.push(line);
            } else if declared && action == test && matches!(k, Line::If) {
                tests.push(line);
            } else {
                valid = false;
                break;
            }
        }
        if valid && !assignments.is_empty() && !tests.is_empty() {
            result.insert(s, Flag::Set(var, false));
            for line in assignments {
                result.insert(line, Flag::Set(var, true));
            }
            for line in tests {
                result.insert(line, Flag::Test(var));
            }
        }
    }
    result
}
fn variants_at<'a>(
    src: &'a str,
    unchanged: bool,
    at: &mut &'a str,
) -> Result<Vec<String>, &'static str> {
    let mut lines = Vec::new();
    let mut chain = Vec::new();
    let mut bindings = Vec::new();
    for s in src.lines() {
        let kind = classify(s)?;
        match kind {
            Line::If | Line::Range => {
                chain.push(0);
                let mut binding = None;
                if matches!(kind, Line::Range) {
                    let actions = crate::scan::scan(s)?;
                    binding = actions[0]
                        .body()
                        .strip_prefix("range ")
                        .and_then(|b| b.split_once(":="))
                        .and_then(|(vars, _)| vars.split_once(','))
                        .map(|(key, _)| key.trim().to_owned());
                }
                bindings.push(binding);
            }
            Line::BlockKey | Line::MapKey | Line::IndentedKey(_) => {
                let actions = crate::scan::scan(s)?;
                let var = actions[0].body();
                let var = if matches!(kind, Line::IndentedKey(_)) {
                    var.split_once('|')
                        .and_then(|(name, _)| key_variable(name))
                        .ok_or("invalid generated key")?
                } else {
                    var
                };
                if var.starts_with('$') && !bindings.iter().flatten().any(|key| key == var) {
                    return Err("dynamic block key requires a matching range binding");
                }
            }
            Line::ElseIf => {
                *chain.last_mut().ok_or("unexpected else if")? += 1;
                lines.extend([(Line::Else, s), (Line::If, s)]);
                continue;
            }
            Line::End => {
                bindings.pop();
                for _ in 0..chain.pop().ok_or("unexpected end")? {
                    lines.push((Line::End, s))
                }
            }
            _ => {}
        }
        lines.push((kind, s));
    }
    if lines.iter().any(|(k, _)| matches!(k, Line::TplDocument)) {
        let start = lines
            .iter()
            .position(|(k, _)| matches!(k, Line::Range))
            .ok_or("tpl must occupy a complete document range")?;
        let (prelude, mut range) = lines.split_at(start);
        while let [rest @ .., (Line::Yaml, text)] = range {
            if !text.trim().is_empty() {
                break;
            }
            range = rest;
        }
        let mut depth = 0usize;
        for &(kind, s) in prelude {
            match kind {
                Line::Comment => {}
                Line::If => depth += 1,
                Line::Else if depth > 0 => {}
                Line::End if depth > 0 => depth -= 1,
                Line::Yaml if s.trim().is_empty() => {}
                _ => return Err("unexpected content before tpl documents"),
            }
        }
        let [
            (Line::Range, _),
            (Line::Yaml, "---"),
            body @ ..,
            (Line::End, _),
        ] = range
        else {
            return Err("tpl must occupy a complete document range");
        };
        let mut arms = body;
        let mut ends = 0;
        while let [
            (Line::If, _),
            (Line::TplDocument, _),
            (Line::Else, _),
            rest @ ..,
        ] = arms
        {
            ends += 1;
            arms = rest;
        }
        if let [(Line::If, _), (Line::TplDocument, _), rest @ ..] = arms {
            ends += 1;
            arms = rest;
        } else if let [(Line::TplDocument, _), rest @ ..] = arms {
            arms = rest;
        } else {
            return Err("incomplete tpl document");
        }
        if depth != 0
            || arms.len() != ends
            || !arms.iter().all(|(k, _)| matches!(k, Line::End))
            || range.iter().any(|(_, s)| s.trim_end().ends_with("-}}"))
        {
            return Err("tpl must occupy a complete document range");
        }
    }
    for i in 1..lines.len() {
        if let (Line::JoinedIndent(n), action) = lines[i]
            && let (Line::Yaml, parent) = lines[i - 1]
            && let Some(key) = parent.trim_start().strip_suffix(':')
            && !key.is_empty()
            && key
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_-.".contains(&b))
            && (lines.get(i + 1).is_some_and(|(k, s)| {
                matches!(k, Line::Yaml)
                    && s.len() - s.trim_start().len() == n
                    && crate::mapping(s.trim_start()).is_some()
            }) || parent.starts_with(' ')
                || lines
                    .get(i + 1)
                    .is_some_and(|(k, _)| matches!(k, Line::End)))
            && n > parent.len() - parent.trim_start().len()
            && n == action.len() - action.trim_start().len()
        {
            lines[i].0 = if !parent.starts_with(' ') && matches!(lines[i + 1].0, Line::Yaml) {
                Line::MappingIndent(n)
            } else {
                Line::NestedIndent(n)
            };
        }
    }
    let flags = boolean_guards(&lines);
    if competing_sources(&lines).is_some() {
        return Err("overlapping block scalar sources");
    }
    fold_equivalent(&mut lines)?;
    if preflight(&lines) == Err("too many reachable branches") {
        group_guarded_children(&mut lines);
        group_siblings(&mut lines)?;
    }
    if unchanged && preflight(&lines) == Err("too many reachable branches") {
        return states::check(&lines, at).map_err(|_| "too many reachable branches");
    }
    preflight(&lines)?;
    let mut results = Vec::new();
    let mut choices = Vec::<bool>::new();
    let mut count = 0;
    let mut budget = if unchanged { 64usize } else { 8usize } * 1024 * 1024;
    let has_range = lines.iter().any(|(k, _)| matches!(k, Line::Range));
    loop {
        if count >= 2048 {
            if unchanged {
                return states::check(&lines, at).map_err(|_| "too many reachable branches");
            }
            return Err("too many reachable branches");
        }

        let mut index = 0;
        let mut choose = || {
            if index == choices.len() {
                choices.push(false)
            }
            index += 1;
            choices[index - 1]
        };
        let repeat = has_range && choose();
        let mut out = String::new();
        let mut stack = Vec::new();
        let mut active = true;
        let mut values = std::collections::HashMap::<&str, bool>::new();
        for &(kind, s) in &lines {
            match kind {
                Line::If | Line::Range => {
                    let start = matches!(kind, Line::Range).then_some(out.len());

                    stack.push((active, false, start));
                    active = active
                        && flags
                            .get(s)
                            .and_then(|op| match op {
                                Flag::Test(var) => values.get(var).map(|v| !*v),
                                _ => None,
                            })
                            .unwrap_or_else(&mut choose);
                }
                Line::Else => {
                    let (parent, seen, start) = stack.last_mut().ok_or("unexpected else")?;
                    if *seen {
                        return Err("duplicate else");
                    }
                    if let Some(begin) = start.take()
                        && active
                    {
                        *at = s;
                        finish_range(&mut out, begin, repeat, budget)?;
                    }
                    *seen = true;
                    active = *parent && !active;
                }
                Line::End => {
                    let (parent, _, start) = stack.pop().ok_or("unexpected end")?;
                    if active && let Some(begin) = start {
                        *at = s;
                        finish_range(&mut out, begin, repeat, budget)?;
                    }
                    active = parent;
                }
                Line::Comment if active => {
                    if let Some(Flag::Set(var, value)) = flags.get(s) {
                        values.insert(var, *value);
                    }
                }
                Line::NestedIndent(n) if active => {
                    if choose() {
                        if choose() {
                            out.pop();
                            out.push_str(" chartfmt_inline_value\n");
                        } else {
                            out.push_str(&" ".repeat(n));
                            out.push_str("\x00\n");
                        }
                    }
                }
                Line::MappingIndent(n) if active => {
                    if choose() {
                        out.push_str(&" ".repeat(n));
                        out.push_str("chartfmt_helper: value\n");
                    }
                }
                Line::JoinedIndent(n) if active => {
                    let prev = out.trim_end().lines().next_back().unwrap_or("");
                    if !crate::mapping(prev.trim_start())
                        .is_some_and(|(_, v)| !v.is_empty() && !v.starts_with(['#', '|', '>']))
                    {
                        return Err("indent could join YAML lines");
                    }
                    if choose() {
                        out.push_str(&" ".repeat(n));
                        out.push_str("\x00\n");
                    }
                }
                Line::Helper(n) if active => {
                    out.push_str(&" ".repeat(n));
                    out.push_str("\x00\n");
                }
                Line::TplDocument if active => out.push_str("chartfmt_document: value\n"),
                Line::BlockKey if active => {
                    let key = &crate::scan::scan(s)?[0];
                    let (_, indicator) = s[key.column + key.text.len()..]
                        .split_once(": ")
                        .ok_or("invalid block key")?;
                    out.push_str(&s[..s.len() - s.trim_start().len()]);
                    out.push_str("chartfmt_dynamic_key: ");
                    out.push_str(indicator);
                    out.push('\n');
                }
                Line::PrintedEntry(n) if active => {
                    if !stack.iter().any(|(_, _, start)| start.is_some()) {
                        return Err("dynamic key outside range");
                    }
                    out.push_str(&" ".repeat(n));
                    out.push_str("chartfmt_dynamic_key: \"value\"\n");
                }
                Line::IndentedKey(width) if active => {
                    let (_, indicator) =
                        s.rsplit_once(':').ok_or("missing dynamic key separator")?;
                    out.push_str(&" ".repeat(width));
                    out.push_str("chartfmt_dynamic_key:");
                    out.push_str(indicator);
                    out.push('\n');
                }
                Line::MapKey if active => {
                    out.push_str(&s[..s.len() - s.trim_start().len()]);
                    out.push_str("chartfmt_dynamic_key:\n");
                }
                Line::MapEntry | Line::FieldEntry if active => {
                    if matches!(kind, Line::MapEntry)
                        && !stack.iter().any(|(_, _, start)| start.is_some())
                    {
                        return Err("dynamic key outside range");
                    }
                    out.push_str(&s[..s.len() - s.trim_start().len()]);
                    out.push_str("chartfmt_dynamic_key: \"value\"\n");
                }
                Line::Inline(n) => {
                    if active {
                        let mask = (0..n).fold(0, |m, i| m | (usize::from(choose()) << i));
                        out.push_str(&inline(s, mask)?);
                        out.push('\n');
                    }
                }
                Line::Yaml | Line::Dynamic if active => append_projection(kind, s, &mut out)?,
                _ => {}
            }
        }
        if !stack.is_empty() {
            return Err("missing end");
        }
        budget = budget
            .checked_sub(out.len().max(src.len() / 8))
            .ok_or("large template expansion")?;
        count += 1;
        let doc = resolve_helpers(out);
        if unchanged {
            crate::validate(&doc)?
        } else {
            results.push(doc)
        }
        let Some(i) = choices.iter().rposition(|&v| !v) else {
            break;
        };
        choices.truncate(i + 1);
        choices[i] = true;
    }
    Ok(results)
}

fn finish_range(
    out: &mut String,
    start: usize,
    repeat: bool,
    budget: usize,
) -> Result<(), &'static str> {
    let body = out[start..].trim_start();
    if !body.is_empty()
        && !body.starts_with("---\n")
        && !(body.starts_with("apiVersion: ")
            && body.ends_with("\n---\n")
            && (out[..start].trim().is_empty()
                || out[..start].trim_end().lines().next_back() == Some("---")))
        && !body.starts_with("- ")
        && !body.starts_with("-\n")
        && !body.starts_with("chartfmt_dynamic_key: ")
        && !body.starts_with("chartfmt_dynamic_key:\n")
    {
        return Err("range must generate list items or dynamic keys");
    }
    if repeat {
        if out.len().saturating_add(out.len() - start) > budget {
            return Err("large template expansion");
        }
        if body.starts_with("chartfmt_dynamic_key:") {
            let repeated = out[start..].replace("chartfmt_dynamic_key:", "chartfmt_second_key:");
            out.push_str(&repeated);
        } else {
            out.extend_from_within(start..);
        }
    }
    Ok(())
}

fn inline(line: &str, mut mask: usize) -> Result<String, &'static str> {
    let mut out = String::new();
    let mut stack = vec![];
    let mut active = true;
    let mut start = 0;
    let mut trim = false;
    for a in crate::scan::scan(line)? {
        let mut literal = &line[start..a.column];
        if trim {
            literal = literal.trim_start_matches(' ')
        }
        if a.left {
            literal = literal.trim_end_matches(' ')
        }
        if active {
            out.push_str(literal)
        }
        let body = a.body();
        if body
            .strip_prefix("if ")
            .or_else(|| body.strip_prefix("with "))
            .is_some_and(expression)
        {
            stack.push((active, active && mask & 1 != 0));
            active &= mask & 1 != 0;
            mask >>= 1;
        } else if body == "else" || body.strip_prefix("else if ").is_some_and(expression) {
            let (parent, taken) = stack.last_mut().ok_or("unmatched inline else")?;
            active = *parent && !*taken && (body == "else" || mask & 1 != 0);
            *taken |= active;
            if body != "else" {
                mask >>= 1
            }
        } else if body == "end" {
            active = stack.pop().ok_or("unmatched inline end")?.0;
        } else if scalar_action(body) && !body.contains("indent") {
            if active {
                out.push_str("chartfmt_value")
            }
        } else {
            return Err("unsupported inline expression");
        }
        start = a.column + a.text.len();
        trim = a.right;
    }
    let tail = &line[start..];
    if trim && tail.trim().is_empty() {
        return Err("right trim can join YAML lines");
    }
    out.push_str(if trim {
        tail.trim_start_matches(' ')
    } else {
        tail
    });
    if !stack.is_empty() {
        return Err("unterminated inline condition");
    }
    Ok(out)
}

fn preflight(lines: &[(Line, &str)]) -> Result<(), &'static str> {
    let mut stack = Vec::new();
    let mut paths = 1usize;
    for &(kind, _) in lines {
        match kind {
            Line::If | Line::Range => {
                stack.push((paths, None));
                paths = 1
            }
            Line::Else => {
                stack.last_mut().ok_or("unexpected else")?.1 = Some(paths);
                paths = 1
            }
            Line::End => {
                let (outer, other) = stack.pop().ok_or("unexpected end")?;
                paths = outer.saturating_mul(paths.saturating_add(other.unwrap_or(1)));
            }
            Line::Inline(n) => paths = paths.saturating_mul(1 << n),
            Line::NestedIndent(_) => paths = paths.saturating_mul(3),
            Line::MappingIndent(_) | Line::JoinedIndent(_) => paths = paths.saturating_mul(2),
            _ => {}
        }
        if paths > 2048 {
            return Err("too many reachable branches");
        }
    }
    Ok(())
}

fn optional_entry<'a>(lines: &[(Line, &'a str)]) -> Option<(usize, usize, &'a str)> {
    let [
        (Line::If, open),
        (kind @ (Line::Yaml | Line::Dynamic), raw),
        tail @ ..,
    ] = lines
    else {
        return None;
    };
    if open.ends_with("-}}") {
        return None;
    }
    let body = raw.trim_start();
    let col = raw.len() - body.len();
    let (key, _) = crate::mapping(body)?;
    if col == 0
        || !key.starts_with(|c: char| c.is_ascii_alphabetic())
        || !body[key.len()..].starts_with(':')
    {
        return None;
    }
    let projected = projection(*kind, raw).ok()?;
    let (_, value) = crate::mapping(projected.trim())?;
    let length = match tail {
        [(Line::End, end), ..]
            if !end.ends_with("-}}")
                && !value.is_empty()
                && value != "-"
                && (value == "\"chartfmt-value\""
                    || value
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || b"_./-".contains(&c))) =>
        {
            3
        }
        [(Line::Helper(n), _), (Line::End, end), ..]
            if !end.ends_with("-}}") && *n > col && body.ends_with(':') && value.is_empty() =>
        {
            4
        }
        _ => return None,
    };
    Some((length, col, key))
}

fn group_siblings(lines: &mut Vec<(Line, &str)>) -> Result<(), &'static str> {
    let boundaries = successor_columns(lines)?;
    let mut grouped = Vec::with_capacity(lines.len());
    let mut i = 0;
    while i < lines.len() {
        let Some((_, col, _)) = optional_entry(&lines[i..]) else {
            grouped.push(lines[i]);
            i += 1;
            continue;
        };
        let mut keys = std::collections::HashSet::new();
        let mut j = i;
        while let Some((len, c, key)) = optional_entry(&lines[j..]) {
            if c != col || !keys.insert(key) {
                break;
            }
            j += len;
        }
        if keys.len() > 1 && boundaries[j] <= col {
            grouped.push(lines[i]);
            while i < j {
                let (len, _, _) = optional_entry(&lines[i..]).ok_or("invalid optional mapping")?;
                grouped.extend_from_slice(&lines[i + 1..i + len - 1]);
                i += len;
            }
            grouped.push(lines[j - 1]);
        } else {
            grouped.extend_from_slice(&lines[i..j]);
            i = j;
        }
    }
    *lines = grouped;
    Ok(())
}

fn successor_columns(lines: &[(Line, &str)]) -> Result<Vec<usize>, &'static str> {
    let mut columns = vec![0; lines.len() + 1];
    let mut stack = Vec::new();
    let mut loops = vec![false; lines.len()];
    for (i, (kind, _)) in lines.iter().enumerate() {
        match kind {
            Line::If | Line::Range => stack.push(matches!(kind, Line::Range)),
            Line::End => loops[i] = stack.pop().ok_or("unexpected end")?,
            _ => {}
        }
    }
    let mut arms = Vec::new();
    for (i, &(kind, s)) in lines.iter().enumerate().rev() {
        let next = columns[i + 1];
        columns[i] = match kind {
            Line::End => {
                let after = if loops[i] { usize::MAX } else { next };
                arms.push(after);
                after
            }
            Line::Else => std::mem::replace(arms.last_mut().ok_or("unexpected else")?, next),
            Line::If | Line::Range => next.max(arms.pop().ok_or("missing end")?),
            Line::Comment => next,
            Line::Yaml if s.trim().is_empty() || s.trim_start().starts_with('#') => next,
            Line::Yaml | Line::Dynamic if crate::mapping(s.trim_start()).is_some() => {
                s.len() - s.trim_start().len()
            }
            Line::Helper(n) => n,
            _ => usize::MAX,
        };
    }
    Ok(columns)
}

fn resolve_helpers(src: String) -> String {
    if !src.contains('\0') {
        return src;
    }
    let lines: Vec<_> = src.lines().collect();
    let mut sequence = vec![false; lines.len()];
    let mut stack: Vec<(usize, bool)> = Vec::new();
    for reverse in [false, true] {
        stack.clear();
        for offset in 0..lines.len() {
            let i = if reverse {
                lines.len() - 1 - offset
            } else {
                offset
            };
            let line = lines[i];
            let body = line.trim_start();
            if body.is_empty() || body.starts_with('#') {
                continue;
            }
            let col = line.len() - body.len();
            if body == "\0" {
                let pos = stack.partition_point(|&(indent, _)| indent < col);
                sequence[i] |= stack.get(pos) == Some(&(col, true));
            } else {
                while stack.last().is_some_and(|&(indent, _)| indent >= col) {
                    stack.pop();
                }
                stack.push((col, body.starts_with("- ") || body == "-"));
            }
        }
    }
    let mut out = String::with_capacity(src.len());
    for (i, &line) in lines.iter().enumerate() {
        if let Some(spaces) = line.strip_suffix('\0') {
            out.push_str(spaces);
            if sequence[i] {
                out.push_str("- ")
            }
            out.push_str("chartfmt_helper: value");
        } else {
            out.push_str(line)
        }
        out.push('\n');
    }
    out
}

pub(super) fn literal_action(body: &str, col: usize) -> bool {
    if let Some((pipeline, width)) = body.rsplit_once("| nindent ") {
        return expression(pipeline) && width.parse::<usize>().is_ok_and(|w| w > col && w <= 128);
    }
    body.strip_suffix("| quote").is_some_and(expression)
        || matches!(body, "end" | "else")
        || binding(body)
        || ["if ", "with ", "range ", "else if "].iter().any(|prefix| {
            body.strip_prefix(prefix)
                .is_some_and(|arg| expression(arg) || binding(arg))
        })
        || (scalar_action(body) && !body.contains("indent"))
}

#[test]
fn helper_runs_respect_collection_boundaries() {
    let run = "  \0\n".repeat(4096);
    let src = format!(
        "items:\n{run}  # trailing example\n  - last\nlabels:\n  \0\nother:\n  - first\n{run}"
    );
    let resolved = resolve_helpers(src);
    assert_eq!(
        resolved.matches("  - chartfmt_helper: value\n").count(),
        8192
    );
    assert!(resolved.contains("labels:\n  chartfmt_helper: value\nother:"));
}

pub(super) fn flow_end(
    lines: &[&str],
    start: usize,
    first: &str,
) -> Result<Option<usize>, &'static str> {
    fn quoted(item: &str) -> Result<bool, &'static str> {
        let mut value = String::new();
        let mut pos = 0;
        for a in crate::scan::scan(item)? {
            if a.left || a.right || !scalar_action(a.body()) {
                return Ok(false);
            }
            value.push_str(&item[pos..a.offset]);
            value.push_str("chartfmt_value");
            pos = a.offset + a.text.len();
        }
        value.push_str(&item[pos..]);
        if !value.starts_with('"') || !value.ends_with('"') || value.matches('"').count() != 2 {
            return Ok(false);
        }
        crate::validate(&value)?;
        Ok(true)
    }
    if !quoted(first)? {
        return Ok(None);
    }
    let col = lines[start].len() - lines[start].trim_start().len();
    let mut depth = 0;
    for (i, raw) in lines.iter().enumerate().skip(start + 1) {
        let line = raw.trim();
        if line == "]" && depth == 0 {
            return Ok(Some(i));
        }
        if raw.len() - raw.trim_start().len() <= col {
            break;
        }
        if let Some(item) = line.strip_prefix(',') {
            if !quoted(item.trim_start())? {
                break;
            }
        } else {
            let actions = crate::scan::scan(line)?;
            if !matches!(actions.as_slice(), [a] if a.text==line && !a.right) {
                break;
            }
            match classify(line)? {
                Line::If => depth += 1,
                Line::Else | Line::ElseIf if depth > 0 => (),
                Line::End if depth > 0 => depth -= 1,
                _ => break,
            }
        }
    }
    Ok(None)
}
