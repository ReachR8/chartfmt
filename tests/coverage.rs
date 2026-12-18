use chartfmt::{ChartHelpers, Config, analyze, analyze_values, format};

fn stable(input: &str, expected: &str) {
    assert_eq!(format(input).unwrap(), expected);
    assert_eq!(format(expected).unwrap(), expected);
    let result = analyze(input);
    assert!(result.issue.is_none());
    assert_eq!(result.output, expected);
}

#[test]
fn directives_preserve_exact_bytes_without_disabling_validation() {
    let input = "# chartfmt-ignore\r\napiVersion:   v1\r\nkind:    Pod\r\nmetadata:\r\n  # chartfmt-off\r\n  name:    example  \r\n  # chartfmt-on\r\n  team:    ops\r\n";
    stable(
        input,
        &input
            .replace("kind:    ", "kind: ")
            .replace("team:    ", "team: "),
    );
    let input =
        "kind:    ConfigMap\n{{- if .enabled }}\n# chartfmt-ignore\nname:    demo\n{{- end }}\n";
    stable(input, &input.replace("kind:    ", "kind: "));
    let input = "data: |\n  # chartfmt-off\n  shell:   text\nkind:    Pod\n";
    stable(input, &input.replace("kind:    ", "kind: "));
    for bad in [
        "# chartfmt-on\n",
        "# chartfmt-off\nx:  a\n",
        "# chartfmt-ignore\n",
        "# chartfmt-off\n# chartfmt-off\n# chartfmt-on\n",
    ] {
        let result = analyze(bad);
        assert!(result.skipped);
        assert_eq!(result.output, bad);
        assert_eq!(result.issue.unwrap().reason, "unmatched chartfmt directive");
    }
    for bad in [
        "kind:   Pod\n# chartfmt-off\nx: [\n# chartfmt-on\n",
        "kind:   Pod\n# chartfmt-ignore\n{{ if .a }}\n",
    ] {
        let result = analyze(bad);
        assert!(result.skipped);
        assert_eq!(result.output, bad);
    }
}
#[test]
fn yaml_values_preserve_literal_go_expressions() {
    let text = "title:   'a {{ else }}'\n# Example {{\nkind:    Pod\n";
    let report = analyze_values(text, &Config::default());
    assert!(report.issue.is_none());
    assert_eq!(report.output, text.replace("kind:    ", "kind: "));
    assert!(analyze(text).issue.is_some());
    assert!(analyze_values("x: [\n# {{\n", &Config::default()).skipped);
}
#[test]
fn preserve_newline_guarantees_and_reject_dangerous_joins() {
    let good = "kind:    Pod\nspec:\n{{- if .Values.test }}\n  x: true\n{{- else -}}\n\n{{ toYaml .Values.extra |nindent 2 }}\n{{- end }}\n";
    stable(good, &good.replace("kind:    ", "kind: "));
    for bad in [
        "---\n{{- if .Values.x -}}\napiVersion: v1\n{{- end }}\n",
        "spec:\n  port: 123\n  {{- if .Values.x -}}\n  other: true\n  {{- end }}\n",
    ] {
        let r = analyze(bad);
        assert_eq!(r.issue.unwrap().reason, "right trim can join YAML lines");
        assert!(r.skipped);
        assert_eq!(r.output, bad);
    }
}
#[test]
fn validation_helpers_and_entire_documents_require_unique_local_definitions() {
    let mut helpers = ChartHelpers::default();
    let assertions = "{{- define \"app.check\" -}}\n{{- if .bad }}{{- fail \"invalid\" }}{{- end }}\n{{- end }}\n";
    let doc = "{{- define \"app.doc\" -}}\napiVersion: v1\nkind: Pod\nmetadata:\n  name: demo\n{{- end }}\n";
    let call = "{{- include \"app.doc\" (dict \"ctx\" $) }}\n";
    let input = "{{- include \"app.check\" . }}\nkind:    Pod\n";
    let config = Config::default();
    assert!(analyze(input).issue.is_some());
    helpers.add(assertions);
    helpers.add(doc);
    let out = helpers.analyze(input, &config);
    assert!(out.issue.is_none());
    assert_eq!(out.output, input.replace("kind:    ", "kind: "));
    assert_eq!(helpers.analyze(&out.output, &config).output, out.output);
    assert!(helpers.analyze(call, &config).issue.is_none());
    assert!(helpers.analyze(&call.repeat(2), &config).issue.is_some());
    assert!(
        helpers
            .analyze(&format!("kind: Pod\n{call}"), &config)
            .issue
            .is_some()
    );
    helpers.add(assertions);
    helpers.add(doc);
    assert!(helpers.analyze(input, &config).issue.is_some());
    assert!(helpers.analyze(call, &config).issue.is_some());
    let mut invalid = ChartHelpers::default();
    invalid.add(&doc.replace("name: demo", "name: ["));
    assert!(invalid.analyze(call, &config).issue.is_some());
}

#[test]
fn support_guarded_required_and_dynamic_scopes() {
    let src = "{{- if .Values.bad -}}\n  {{ required \"invalid\" (index (dict) \".\") }}\n{{- end }}\nkind:   Pod\n";
    stable(src, &src.replace("kind:   ", "kind: "));
    let src = "{{- $ctx := dict \"a\" . }}\nkind:   Pod\nname: {{ include \"app.name\" $ctx }}\n";
    stable(src, &src.replace("kind:   ", "kind: "));
    assert!(
        analyze("{{ required \"not silent\" .Values.key }}\nkind: Pod\n")
            .issue
            .is_some()
    );
}

#[test]
fn range_flag_prevents_impossible_empty_fallback() {
    let src = "kind:   ConfigMap\ndata:\n{{- $found := false }}\n{{- range $key, $item := .Values.items }}\n{{- $found = true }}\n  {{ $key }}: {{ $item | quote }}\n{{- end }}\n{{- if not $found }}\n  {}\n{{- end }}\n";
    stable(src, &src.replace("kind:   ", "kind: "));
    let unknown = src.replace("$found = true", "$found = .Values.unknown");
    assert!(analyze(&unknown).issue.is_some());
}

#[test]
fn escaped_apostrophes_trimmed_images_and_literal_values() {
    for input in [
        "description:   'The user''s temporary\n  token isn''t stored.'\nkind:   Pod\n",
        "image: \"{{- include \"demo.image\" . }}:{{ .Values.tag }}\"\nkind:   Pod\n",
    ] {
        stable(
            input,
            &input
                .replace("kind:   ", "kind: ")
                .replace("description:   ", "description: "),
        );
    }
    let src = "# chartfmt-ignore\nkeep:   this\nexpr: '{{ unknown }}'\nkind:   Pod\n";
    assert_eq!(
        analyze_values(src, &Config::default()).output,
        src.replace("kind:   ", "kind: ")
    );
}
