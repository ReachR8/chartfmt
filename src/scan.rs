//! Locate actions in the original UTF-8 without interpreting Go expressions.
#[derive(Debug, PartialEq)]
pub struct Action<'a> {
    pub offset: usize,
    pub line: usize,
    pub column: usize,
    pub text: &'a str,
    pub left: bool,
    pub right: bool,
}
pub fn scan(mut src: &str) -> Result<Vec<Action<'_>>, &'static str> {
    let size = src.len();
    let mut line = 1;
    let mut col = 0;
    let mut actions = Vec::new();
    while let Some(start) = src.find("{{") {
        advance(&src[..start], &mut line, &mut col);
        src = &src[start..];
        let b = src.as_bytes();
        let left = src.starts_with("{{-") && matches!(b.get(3), Some(b' ' | b'\t' | b'\r' | b'\n'));
        let mut i = if left { 4 } else { 2 };
        if src[i..].starts_with("/*") {
            i += 4 + src[i + 2..]
                .find("*/")
                .ok_or("unterminated template comment")?;
            if src[i..].starts_with(" -}}") {
                i += 2;
            }
            if !src[i..].starts_with("}}") {
                return Err("invalid template comment ending");
            }
        } else {
            let mut quote = None;
            while i < b.len() {
                let c = b[i];
                if let Some(q) = quote {
                    if c == q {
                        quote = None
                    } else if q != b'`' && c == b'\\' {
                        i += 1;
                    }
                } else if matches!(c, b'"' | b'\'' | b'`') {
                    quote = Some(c)
                } else if c == b'}' && b.get(i + 1) == Some(&b'}') {
                    break;
                }
                i += 1;
            }
            if i >= b.len() {
                return Err("unterminated action or string");
            }
        }
        let right = b[i - 1] == b'-' && matches!(b[i - 2], b' ' | b'\t' | b'\r' | b'\n');
        let text = &src[..i + 2];
        actions.push(Action {
            offset: size - src.len(),
            text,
            left,
            right,
            line,
            column: col,
        });
        advance(text, &mut line, &mut col);
        src = &src[i + 2..];
    }
    Ok(actions)
}

#[test]
fn boundaries() {
    let input = "{{- /* }} */ -}} {{ printf \"}}\" `a\n}}` }}";
    let actions = scan(input).unwrap();
    assert_eq!(actions.len(), 2);
    assert!(actions[0].left && actions[0].right);
    assert_eq!(actions[1].text, "{{ printf \"}}\" `a\n}}` }}");
}

fn advance(s: &str, line: &mut usize, col: &mut usize) {
    for b in s.bytes() {
        if b == b'\n' {
            *line += 1;
            *col = 0
        } else {
            *col += 1
        }
    }
}
impl Action<'_> {
    pub fn body(&self) -> &str {
        let start = 2 + usize::from(self.left);
        let end = self.text.len() - 2 - usize::from(self.right);
        self.text[start..end].trim()
    }
}
