use crate::scan::Action;
/// The first construct that prevented full verification.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Diagnostic {
    /// One-based source line, or the start of an ambiguous construct.
    pub line: usize,
    /// Human-readable explanation. Wording may change between releases.
    pub reason: &'static str,
}

#[derive(Debug)]
pub struct Block<'a> {
    pub kind: &'a str,
    pub open: usize,
    pub close: usize,
    pub branches: Vec<usize>,
}

pub(crate) fn compact_control(body: &str) -> Option<(&'static str, &str)> {
    ["if", "with", "range"].into_iter().find_map(|keyword| {
        let rest = body.strip_prefix(keyword)?;
        rest.starts_with('.').then_some((keyword, rest))
    })
}

pub fn blocks<'a>(actions: &'a [Action<'a>]) -> Result<Vec<Block<'a>>, Diagnostic> {
    let mut blocks: Vec<Block> = vec![];
    let mut stack: Vec<usize> = vec![];
    for (i, a) in actions.iter().enumerate() {
        let err = |reason| Diagnostic {
            line: a.line,
            reason,
        };
        let body = a.body();
        if !body.starts_with("/*") && !balanced(body) {
            return Err(err("unbalanced parentheses or incomplete pipeline"));
        }
        let mut words = body.split_whitespace();
        let head = words.next().ok_or_else(|| err("empty action"))?;
        let compact = compact_control(body);
        let head = compact.map_or(head, |(keyword, _)| keyword);
        match head {
            "if" | "with" | "range" | "define" | "block" => {
                if compact.is_none() && words.next().is_none() {
                    return Err(err("missing block argument"));
                }
                if stack.len() >= 128 {
                    return Err(err("deep template nesting"));
                }
                stack.push(blocks.len());
                blocks.push(Block {
                    kind: head,
                    open: i,
                    close: i,
                    branches: vec![],
                });
            }
            "else" => {
                let &id = stack.last().ok_or_else(|| err("unexpected else"))?;
                let b = &mut blocks[id];
                if matches!(b.kind, "define" | "block")
                    || b.branches
                        .last()
                        .is_some_and(|&j| actions[j].body() == "else")
                {
                    return Err(err("unexpected else"));
                }
                if body != "else"
                    && !(matches!(words.next(), Some("if" | "with")) && words.next().is_some())
                {
                    return Err(err("invalid else branch"));
                }
                b.branches.push(i);
            }
            "end" => {
                if body != "end" {
                    return Err(err("invalid end"));
                }
                let id = stack.pop().ok_or_else(|| err("unexpected end"))?;
                blocks[id].close = i;
            }
            _ => {}
        }
    }
    if let Some(id) = stack.pop() {
        return Err(Diagnostic {
            line: actions[blocks[id].open].line,
            reason: "missing end",
        });
    }
    Ok(blocks)
}
fn balanced(body: &str) -> bool {
    let mut depth = 0;
    let mut quote = None;
    let mut escape = false;
    for c in body.chars() {
        if let Some(q) = quote {
            if escape {
                escape = false
            } else if q != '`' && c == '\\' {
                escape = true
            } else if c == q {
                quote = None
            }
        } else {
            match c {
                '(' => depth += 1,
                ')' => {
                    if depth == 0 {
                        return false;
                    }
                    depth -= 1;
                }
                '"' | '\'' | '`' => quote = Some(c),
                _ => {}
            }
        }
    }
    depth == 0 && quote.is_none() && !body.ends_with(['|', '='])
}
#[test]
fn nesting() {
    let a =
        crate::scan::scan("{{ if .x }}\n  {{ range .y }}{{end}}{{ else if .z }}{{ end }}").unwrap();
    let b = blocks(&a).unwrap();
    assert_eq!(
        (a[1].line, a[1].column, b[0].close, b[1].close),
        (2, 2, 4, 2)
    );
    assert_eq!(b[0].branches, [3]);
}
