use chartfmt::{ChartHelpers, Config, analyze, format};

fn stable(src: &str, expected: &str) {
    let out = format(src).unwrap();
    assert_eq!(out, expected);
    assert_eq!(format(&out).unwrap(), out);
}

#[test]
fn bounded_range_else_and_item_mapping() {
    let mut src = String::from(
        "spec:\n  replicas:    3\n  constraints:\n  {{- range .Values.items }}\n  - {{ . | toYaml | indent 4 | trim }}\n    labelSelector:\n      key:   demo\n  {{- else }}\n  - fallback:   true\n  {{- end }}\n",
    );
    let expected = src.replace(":    3", ": 3").replace(":   ", ": ");
    stable(&src, &expected);
    for i in 0..18 {
        src.push_str(&format!("  {{{{- if .Values.flag{i} }}}}\n  item{i}:   yes\n  {{{{- else }}}}\n  item{i}:   no\n  {{{{- end }}}}\n"));
    }
    stable(&src, &src.replace(":    3", ": 3").replace(":   ", ": "));
    for bad in [
        src.replace("indent 4", "indent 2"),
        src.replace("true\n", "true\n       bad: nested\n"),
        src.replace("item14:   yes", "item14:   yes\n    bad: nested"),
    ] {
        assert!(format(&bad).is_err());
    }
    let bad = src.replace("item14:   yes", "item14:   yes\n    bad: nested");
    let issue = analyze(&bad).issue.unwrap();
    assert_eq!(bad.lines().nth(issue.line - 1).unwrap(), "    bad: nested");
}

#[test]
fn preserve_embedded_configuration() {
    for indicator in ["|-", "|+", "|", ">-", ">+", ">"] {
        let src = format!(
            "kind:   ConfigMap\r\ndata:\r\n  config.yml: {indicator}\r\n    port:    {{{{ template \"demo.port\". }}}}  \r\n    {{{{- if .Values.enabled }}}}\r\n    keep:    whitespace\r\n    {{{{- end }}}}\r\n  next:    ok\r\n"
        );
        stable(
            &src,
            &src.replace("   ConfigMap", " ConfigMap")
                .replace("    ok", " ok"),
        );
        assert!(format(&src.replace("end }}", "end -}}")).is_err());
    }
}

#[test]
fn guarded_named_mapping_needs_unambiguous_definition() {
    let src = "kind:   ConfigMap\ndata:\n  {{- template \"demo.labels\" . }}\n  other:    safe\n";
    let def = "{{- define \"demo.labels\" -}}\n  {{- if .Values.enabled }}\n  flag: true\n  {{- end }}\n{{- end -}}";
    let mut helpers = ChartHelpers::default();
    let config = Config::default();
    assert!(helpers.analyze(src, &config).issue.is_some());
    helpers.add(def);
    let r = helpers.analyze(src, &config);
    assert!(r.issue.is_none());
    assert_eq!(
        r.output,
        src.replace("   ConfigMap", " ConfigMap")
            .replace("    safe", " safe")
    );
    assert_eq!(helpers.analyze(&r.output, &config).output, r.output);
    helpers.add(def);
    assert!(helpers.analyze(src, &config).issue.is_some());
    for bad in [
        def.replace("flag: true", "  flag: true"),
        def.replace("flag: true", "{{ template \"demo.labels\" . }}"),
        def.replace("enabled }}", "enabled -}}"),
    ] {
        let mut context = ChartHelpers::default();
        context.add(&bad);
        assert!(context.analyze(src, &config).issue.is_some());
    }
}

#[test]
fn unsafe_inline_collection_is_reported() {
    let src = "kind: Service\nspec:\n  ipFamilies: {{ toYaml .Values.ipFamily.families }}\n";
    let r = analyze(src);
    assert_eq!(r.output, src);
    let issue = r.issue.unwrap();
    assert_eq!(issue.line, 3);
    assert!(issue.hint().contains("nindent"));
    assert!(issue.action(src).unwrap().contains("toYaml"));
}

#[test]
fn raw_regex_password_and_relabelings() {
    let src = r#"kind:   Secret
data:
  {{- if regexMatch `^(a|b)\.test$` .Values.name }}
  passwd: {{ htpasswd .Values.user .Values.password | b64enc | quote }}
  {{- end }}
  rules:
{{ tpl (toYaml .Values.rules | indent 4) . }}
"#;
    stable(src, &src.replace("   Secret", " Secret"));
    assert!(format(&src.replace("indent 4", "indent 129")).is_err());
}

#[test]
fn conditional_parent_requires_implication_on_every_arm() {
    let mut src = String::from(
        "spec:\n  name:   demo\n  {{- if or .Values.a .Values.b }}\n  group:\n  {{- end }}\n  {{- with .Values.a }}\n    key:   x\n  {{- end }}\n  {{- if eq .Values.b \"yes\" }}\n    kind:   first\n  {{- else if eq .Values.b \"no\" }}\n    kind:   other\n  {{- end }}\n",
    );
    for i in 0..14 {
        src.push_str(&format!("  {{{{- if .Values.flag{i} }}}}\n  item{i}: yes\n  {{{{- else }}}}\n  item{i}: no\n  {{{{- end }}}}\n"));
    }
    stable(&src, &src.replace(":   ", ": "));
    for bad in [
        src.replace("with .Values.a", "with .Values.c"),
        src.replace("else if eq .Values.b \"no\"", "else"),
        src.replace("eq .Values.b \"yes\"", "eq .Values.b \"\""),
    ] {
        assert!(format(&bad).is_err());
    }
}
