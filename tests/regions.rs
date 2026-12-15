#[test]
fn protected_suffix() {
    let s = "apiVersion:    v1\r\nkind:   Pod\r\nmetadata:\r\n  name: {{ custom . }}\r\n  key:    tail\r\n";
    let r = chartfmt::analyze(s);
    assert!(!r.skipped);
    assert_eq!(r.issue.unwrap().line, 4);
    assert_eq!(
        r.output,
        s.replace("    v1", " v1").replace("   Pod", " Pod")
    );
    assert_eq!(chartfmt::analyze(&r.output).output, r.output);
}
#[test]
fn definitions() {
    for start in ["define \"demo\"", "block \"demo\" ."] {
        let s = format!("{{{{- {start} -}}}}\n  body:    preserve\n{{{{- end }}}}\nkind:    Pod\n");
        let r = chartfmt::analyze(&s);
        assert_eq!(r.output, s.replace("    Pod", " Pod"));
        assert!(r.issue.is_some());
    }
}

#[test]
fn broken_actions_are_never_partial() {
    for body in [
        "{{ if and (.Values.a }}\nx:  y\n{{ end }}",
        "{{ .Values.x | }}",
        "{{ $x := }}",
    ] {
        let src = format!("kind:    ConfigMap\n{body}\n");
        let r = chartfmt::analyze(&src);
        assert!(r.skipped);
        assert_eq!(r.output, src);
        assert_eq!(r.issue.unwrap().line, 2);
    }
}

#[test]
fn multiline_crlf() {
    let input = include_str!("fixtures/format/multiline.in.yaml").replace('\n', "\r\n");
    let expected = include_str!("fixtures/format/multiline.out.yaml").replace('\n', "\r\n");
    assert_eq!(chartfmt::format(&input).unwrap(), expected);
}

#[test]
fn stray_terminator() {
    let s = "{{- define \"a\" -}}\n{{- end }}\nstray\n*/}}\n{{- define \"b\" }}{{ end }}";
    let r = chartfmt::analyze(s);
    assert!(r.skipped);
    assert_eq!(r.output, s);
    assert_eq!(r.issue.unwrap().line, 4);
}

#[test]
fn helpers_preserve_literals_and_inline_whitespace() {
    let s = "{{- define \"x\" -}}\r\n{{- if .Values.flag }}\r\n  key:    {{ .name }}\r\n    {{ printf `one\r\n   two` }}\r\n{{- end }}\r\n{{- end }}";
    let formatted = chartfmt::format(s).unwrap();
    assert_eq!(
        formatted,
        s.replace("{{- if", "  {{- if")
            .replacen("{{- end }}", "  {{- end }}", 1)
    );
    assert_eq!(chartfmt::format(&formatted).unwrap(), formatted);
}

#[test]
fn independent_documents() {
    let s = "a:   one\r\n---\r\n{{ unknown . }}\r\n---\r\nb:   two\r\n";
    let report = chartfmt::analyze(s);
    assert!(!report.skipped);
    assert_eq!(report.issue.unwrap().line, 3);
    assert_eq!(report.output, s.replace(":   ", ": "));
    assert_eq!(chartfmt::analyze(&report.output).output, report.output);
    for s in [
        "{{ if .Values.x }}\n---\nb:   y\n",
        "{{ unknown . -}}\n---\nb:   y\n",
        "{{ printf `abc\n---\nb:   y\n` }}",
    ] {
        assert_eq!(chartfmt::analyze(s).output, s);
    }
}
#[test]
fn invalid_inline_branch() {
    let src = "kind:   Pod\nargs: [first{{ if .Values.flag }}, [{{ end }}]\n";
    assert!(chartfmt::format(src).is_err());
}
