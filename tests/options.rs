use std::{fs, process::Command};
#[test]
fn config() {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("config.json");
    let file = dir.path().join("demo.yaml");
    let run = || {
        Command::new(env!("CARGO_BIN_EXE_chartfmt"))
            .arg("--config")
            .arg(&config)
            .arg("--write")
            .arg(&file)
            .output()
            .unwrap()
            .status
            .code()
    };
    let input = "metadata:\n       name:   {{ .Values.title | quote }}\n";
    fs::write(&file, input).unwrap();
    for bad in [
        r#"{"indent_size":-1}"#,
        r#"{"helper_indent_size":9}"#,
        r#"{"unknown":true}"#,
        "{",
    ] {
        fs::write(&config, bad).unwrap();
        assert_eq!(run(), Some(2));
        assert_eq!(fs::read_to_string(&file).unwrap(), input);
    }
    fs::write(
        &config,
        r#"{"indent_size":4,"helper_indent_size":3,"partial_writes":false}"#,
    )
    .unwrap();
    assert_eq!(run(), Some(0));
    assert_eq!(
        fs::read_to_string(&file).unwrap(),
        "metadata:\n    name: {{ .Values.title | quote }}\n"
    );
    let partial = "kind:    Pod\nmetadata:\n  name: {{ custom . }}\n";
    fs::write(&file, partial).unwrap();
    assert_eq!(run(), Some(2));
    assert_eq!(fs::read_to_string(&file).unwrap(), partial);
    fs::write(
        &file,
        "{{- define \"test\" }}\n{{- .Values.x }}\n{{- end }}",
    )
    .unwrap();
    assert_eq!(run(), Some(0));
    assert!(
        fs::read_to_string(&file)
            .unwrap()
            .contains("\n   {{- .Values.x }}")
    );
}
#[test]
fn deep_branch() {
    let nested = |body: &str| {
        format!(
            "{}{}{}",
            "{{ if .Values.x }}\n".repeat(24),
            body,
            "{{ end }}\n".repeat(24)
        )
    };
    assert_eq!(
        chartfmt::format(&nested("key:   value\n")).unwrap(),
        nested("key: value\n")
    );
    assert!(chartfmt::format(&nested("key: x\n  bad: nested\n")).is_err());
    assert!(chartfmt::format(&"{{ if .Values.x }}\na: b\n{{ end }}\n".repeat(13)).is_err());
}

#[test]
fn equivalent_arms_do_not_multiply_paths() {
    let mut src = String::from("kind:    ConfigMap\n");
    for i in 0..14 {
        src.push_str(&format!("{{{{ if .Values.enabled }}}}\nkey{i}: {{{{ .Values.a | quote }}}}\n{{{{ else }}}}\nkey{i}: {{{{ .Values.b | quote }}}}\n{{{{ end }}}}\n"));
    }
    let out = chartfmt::format(&src).unwrap();
    assert_eq!(out, src.replace("    ConfigMap", " ConfigMap"));
    assert_eq!(chartfmt::format(&out).unwrap(), out);
    let bad = src.replacen("key0: {{ .Values.b | quote }}", "  invalid: nested", 1);
    assert!(chartfmt::format(&bad).is_err());
}

#[test]
fn nested_indent_boundaries() {
    let src = "kind:   Pod\r\nmetadata:\r\n  labels:\r\n    {{- include \"app.labels\" . | indent 4 }}\r\n  name: demo\r\n";
    let out = chartfmt::format(src).unwrap();
    assert_eq!(out, src.replace("   Pod", " Pod"));
    assert_eq!(chartfmt::format(&out).unwrap(), out);
    for unsafe_src in [
        src.replace("indent 4", "indent 2"),
        src.replace("labels:", "labels: |"),
        src.replace("labels:", "labels: # note"),
    ] {
        assert!(chartfmt::format(&unsafe_src).is_err());
    }
}

#[test]
fn optional_mapping_boundaries() {
    let mut src = String::from("kind:   ConfigMap\ndata:\n");
    for i in 0..14 {
        src.push_str(&format!(
            "{{{{- if .Values.flag{i} }}}}\n  key{i}:   value\n{{{{- end }}}}\n"
        ));
    }
    let expected = src.replace(":   ", ": ");
    assert_eq!(chartfmt::format(&src).unwrap(), expected);
    assert_eq!(chartfmt::format(&expected).unwrap(), expected);
    for suffix in [
        "    child: value\n",
        "{{ if .Values.last }}\n  other: value\n{{ else }}\n    child: value\n{{ end }}\n",
        "{{ if .Values.last }}\n  other: value\n{{ end }}\n    child: value\n",
        "{{- include \"labels\" . | indent 2 }}\n",
    ] {
        assert_eq!(
            chartfmt::format(&format!("{src}{suffix}")),
            Err("too many reachable branches")
        );
    }
    let duplicate = (0..14).fold(src, |s, i| s.replace(&format!("key{i}:"), "same:"));
    assert!(chartfmt::format(&duplicate).is_err());
}

#[test]
fn wrapped_plain_text_and_trim_boundaries() {
    let src = "description:    A long description\r\n  across two lines\r\n  and a third\r\nkind:   Example\r\n";
    let out = chartfmt::format(src).unwrap();
    assert_eq!(
        out,
        "description: A long description\r\n  across two lines\r\n  and a third\r\nkind: Example\r\n"
    );
    assert_eq!(chartfmt::format(&out).unwrap(), out);
    for start in ["---", "# chart metadata"] {
        let input =
            format!("{{{{- if .Values.enabled -}}}}\n{start}\nkind:   Example\n{{{{- end }}}}\n");
        let result = chartfmt::format(&input).unwrap();
        assert_eq!(result, input.replace("   Example", " Example"));
        assert_eq!(chartfmt::format(&result).unwrap(), result);
        assert!(chartfmt::format(&format!("previous: value\n{input}")).is_err());
    }
    assert!(chartfmt::format("title: test\n  nested: invalid\n").is_err());
    assert!(chartfmt::format("title: test\n  text {{ unknown . }}\n").is_err());
}

#[test]
fn generated_document_boundaries() {
    let doc = "{{ range .Values.extra }}\n---\n{{ tpl . $ }}\n{{ end }}\n";
    assert_eq!(chartfmt::format(doc).unwrap(), doc);
    for input in [
        doc.replace("---\n", ""),
        doc.replace("tpl .", "tpl .Values.body"),
        doc.replace("{{ tpl", "{{- tpl"),
        doc.replace("{{ end", "other: x\n{{ end"),
        "data:\n  {{ tpl . $ }}\n".into(),
    ] {
        assert!(chartfmt::format(&input).is_err(), "{input}");
    }
    let key = "data:\r\n  {{ .Values.filename }}: >-\r\n    keep:    literal\r\n  next:   ok\r\n";
    let out = chartfmt::format(key).unwrap();
    assert_eq!(out, key.replace("   ok", " ok"));
    assert_eq!(chartfmt::format(&out).unwrap(), out);
    assert!(chartfmt::format(&key.replace(".Values.filename", "$missing")).is_err());
    assert!(
        chartfmt::format(
            "{{ range $key, $value := .Values.files }}\n  {{ $wrong }}: |\n    value\n{{ end }}\n"
        )
        .is_err()
    );
}
#[test]
fn large_template_states() {
    let mut src = String::from("kind: Example\nspec:\n");
    for i in 0..18 {
        src.push_str(&format!("{{{{ if .Values.flag{i} }}}}\n  key{i}: yes\n{{{{ else }}}}\n  key{i}: no\n{{{{ end }}}}\n"));
    }
    assert_eq!(chartfmt::format(&src).unwrap(), src);
    assert!(chartfmt::format(&src.replace("key15: no", "key15: no\n    bad: nested")).is_err());
    assert!(chartfmt::format(&src.replace("kind: Example", "kind:    Example")).is_err());
    let manifest = src.replace("kind: Example", "apiVersion:   apps/v1\nkind:   Deployment");
    assert_eq!(
        chartfmt::format(&manifest).unwrap(),
        manifest.replace(":   ", ": ")
    );
    assert!(chartfmt::format(&manifest.replace("apps/v1", "{{ .Values.version }}")).is_err());
}
#[test]
fn preserve_commented_examples() {
    let input = "# example {{ .Values.x }}\r\nitems:\r\n-   one\r\n";
    let out = chartfmt::format(input).unwrap();
    assert_eq!(out, "# example {{ .Values.x }}\r\nitems:\r\n  - one\r\n");
    assert_eq!(chartfmt::format(&out).unwrap(), out);
}

#[test]
fn nearest_config_and_preflight() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let child = root.join("chart/templates");
    fs::create_dir_all(&child).unwrap();
    let parent = root.join("values.yaml");
    let template = child.join("example.yaml");
    let input = "metadata:\n       name:   demo\n";
    for file in [&parent, &template] {
        fs::write(file, input).unwrap();
    }
    fs::write(root.join(".chartfmt.toml"), "indent_size = 3\n").unwrap();
    let nested = root.join("chart/.chartfmt.toml");
    fs::write(&nested, "unknown = true").unwrap();
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_chartfmt"))
            .current_dir(root)
            .args(args)
            .output()
            .unwrap()
    };
    let failed = run(&["--write", "values.yaml", "chart"]);
    assert_eq!(failed.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&failed.stderr).contains(".chartfmt.toml"));
    assert_eq!(fs::read_to_string(&parent).unwrap(), input);
    fs::write(root.join("override.json"), r#"{"indent_size":1}"#).unwrap();
    let overridden = run(&["--config", "override.json", "chart/templates/example.yaml"]);
    assert_eq!(overridden.stdout, b"metadata:\n name: demo\n");
    fs::write(
        &nested,
        "# nested settings\nindent_size = 4\npartial_writes = false\n",
    )
    .unwrap();
    assert!(run(&["--write", "values.yaml", "chart"]).status.success());
    assert_eq!(
        fs::read_to_string(parent).unwrap(),
        "metadata:\n   name: demo\n"
    );
    assert_eq!(
        fs::read_to_string(template).unwrap(),
        "metadata:\n    name: demo\n"
    );
}
#[test]
fn preserved_yaml_and_invalid_boundaries() {
    let src = "defaults:   &settings\n  retry:   2\napp:\n  <<: *settings\n  description:   'wrap\n    words:    here'\n";
    let out = chartfmt::format(src).unwrap();
    assert_eq!(
        out,
        "defaults: &settings\n  retry: 2\napp:\n  <<: *settings\n  description: 'wrap\n    words:    here'\n"
    );
    assert_eq!(chartfmt::format(&out).unwrap(), out);
    for bad in [
        "title: 'broken\n  still open\n",
        "a: *missing\n",
        "first: ok\n{{- if .Values.test -}}\nnext: bad\n{{ end }}\n",
        "name: \"bad\\d\"\n",
    ] {
        assert!(chartfmt::format(bad).is_err(), "{bad}");
    }
}

#[test]
fn large_sequence_spacing_and_scalar_contents() {
    let mut src = String::from(
        "spec:\n  args:\n    - |\n      echo {{ .Values.message }}\n      - name:    keep\n  env:\n",
    );
    for i in 0..16 {
        src.push_str(&format!("    {{{{- if .Values.flag{i} }}}}\n    - name:  FLAG{i}\n      value: yes\n    {{{{- else }}}}\n    - name:  ALT{i}\n      value: no\n    {{{{- end }}}}\n"));
    }
    let expected = src
        .replace("- name:  FLAG", "- name: FLAG")
        .replace("- name:  ALT", "- name: ALT");
    assert_eq!(chartfmt::format(&src).unwrap(), expected);
    assert_eq!(chartfmt::format(&expected).unwrap(), expected);
    assert!(chartfmt::format(&src.replace("value: no", "value: no\n        nested: bad")).is_err());
}

#[test]
fn boolean_spacing_in_large_templates() {
    let mut src = String::from("spec:\n  readOnly:   true\n");
    for i in 0..16 {
        src.push_str(&format!("  {{{{- if .Values.flag{i} }}}}\n  item{i}: yes\n  {{{{- else }}}}\n  item{i}: no\n  {{{{- end }}}}\n"));
    }
    let out = chartfmt::format(&src).unwrap();
    assert_eq!(out, src.replace("   true", " true"));
    assert_eq!(chartfmt::format(&out).unwrap(), out);
    assert!(chartfmt::format(&src.replace("true", "true\n    child: bad")).is_err());
}
