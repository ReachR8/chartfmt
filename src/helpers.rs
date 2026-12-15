//! Only move leading spaces that Go's left trim removes from rendered text.
use crate::{
    Result,
    scan::{Action, scan},
    structure::Block,
};

fn head<'a>(a: &'a Action) -> &'a str {
    a.body().split_whitespace().next().unwrap_or("")
}

pub fn definitions(
    src: &str,
    actions: &[Action],
    blocks: &[Block],
    width: usize,
    mut literal_line: Option<&mut Option<usize>>,
) -> Result<Option<String>> {
    if !blocks.iter().any(|b| b.kind == "define") {
        return Ok(None);
    }
    let mut depth = 0usize;
    let mut last = 0;
    let mut out = String::with_capacity(src.len());
    let mut cursor = 0;
    for a in actions {
        let kind = head(a);
        let gap = &src[last..a.offset];
        let literal = depth == 0 && !gap.trim_matches([' ', '\r', '\n', '\t']).is_empty();
        if literal {
            if let Some(line) = literal_line.as_mut() {
                let prefix = &src
                    [..last + gap.len() - gap.trim_start_matches([' ', '\r', '\n', '\t']).len()];
                line.get_or_insert_with(|| prefix.bytes().filter(|&b| b == b'\n').count() + 1);
            } else if gap.contains("*/}}") {
                return Err("unmatched comment terminator outside helper definitions");
            } else {
                return Ok(None);
            }
        }
        if depth == 0 && !(kind == "define" || a.body().starts_with("/*")) {
            return Ok(None);
        }
        if kind == "define" {
            let name = a.body()["define".len()..].trim();
            if depth != 0
                || !name.starts_with('"')
                || !name.ends_with('"')
                || name.len() < 3
                || name[1..name.len() - 1].contains('"')
            {
                return Err("unsupported helper definition");
            }
        }
        let level = depth.saturating_sub(usize::from(matches!(kind, "end" | "else")));
        let begin = a.offset - a.column;
        last = a.offset + a.text.len();
        if !literal
            && a.left
            && src[begin..a.offset].bytes().all(|b| b == b' ')
            && src[last..]
                .split('\n')
                .next()
                .unwrap_or("")
                .trim_matches([' ', '\t', '\r'])
                .is_empty()
        {
            out.push_str(&src[cursor..begin]);
            out.push_str(&" ".repeat(width * level));
            cursor = a.offset;
        }
        match kind {
            "if" | "with" | "range" | "define" | "block" => depth += 1,
            "end" => depth -= 1,
            _ => {}
        }
    }
    if let Some(line) = literal_line.as_mut() {
        if !src[last..].trim().is_empty() {
            line.get_or_insert_with(|| {
                src[..src.len() - src[last..].trim_start().len()]
                    .bytes()
                    .filter(|&b| b == b'\n')
                    .count()
                    + 1
            });
        }
    } else if !src[last..].trim_matches([' ', '\r', '\n', '\t']).is_empty() {
        return Ok(None);
    }
    out.push_str(&src[cursor..]);
    // Compare every action and every literal segment after left trimming.
    let after = scan(&out)?;
    if actions.len() != after.len() {
        return Err("helper action count changed");
    }
    let (mut old, mut new) = (0, 0);
    for (a, b) in actions.iter().zip(after) {
        let left = &src[old..a.offset];
        let right = &out[new..b.offset];
        if a.text != b.text
            || (left != right
                && (!a.left || left.trim_end_matches(' ') != right.trim_end_matches(' ')))
        {
            return Err("helper output changed");
        }
        old = a.offset + a.text.len();
        new = b.offset + b.text.len();
    }
    if src[old..] != out[new..] {
        return Err("helper suffix changed");
    }
    Ok(Some(out))
}
