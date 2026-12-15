use std::{
    fs,
    io::Write,
    process::{Command, Stdio},
};
fn cli() -> Command {
    Command::new(env!("CARGO_BIN_EXE_chartfmt"))
}

#[test]
fn fixtures() {
    for mode in ["format", "skip"] {
        for entry in fs::read_dir(format!("tests/fixtures/{mode}")).unwrap() {
            let path = entry.unwrap().path();
            let Some(base) = path.to_str().unwrap().strip_suffix(".in.yaml") else {
                continue;
            };
            let input = fs::read_to_string(&path).unwrap();
            let expected = fs::read_to_string(format!("{base}.out.yaml")).unwrap();
            let preview = cli().arg(&path).output().unwrap();
            assert!(preview.status.success(), "{base}");
            assert_eq!(preview.stdout, expected.as_bytes(), "{base}");
            assert_eq!(fs::read_to_string(&path).unwrap(), input);
            if mode == "format" {
                assert!(
                    preview.stderr.is_empty(),
                    "{base}: {:?}",
                    String::from_utf8_lossy(&preview.stderr)
                );
                assert_eq!(chartfmt::format(&expected).unwrap(), expected, "{base}");
            } else {
                assert_eq!(input, expected);
                assert!(String::from_utf8_lossy(&preview.stderr).contains("skipped"));
                let dir = tempfile::tempdir().unwrap();
                let file = dir.path().join("skip.yaml");
                fs::write(&file, &input).unwrap();
                for flag in ["--check", "--write"] {
                    assert_eq!(
                        cli().arg(flag).arg(&file).output().unwrap().status.code(),
                        Some(2)
                    );
                    assert_eq!(fs::read_to_string(&file).unwrap(), input);
                }
            }
        }
    }
}
#[test]
fn check_and_write() {
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("a.yaml");
    let b = dir.path().join("b.yaml");
    fs::write(&a, "key:   one\r\n").unwrap();
    fs::write(&b, "name:  two").unwrap();
    let run = |args: &[&str]| {
        cli()
            .args(args)
            .arg(&a)
            .arg(&b)
            .output()
            .unwrap()
            .status
            .code()
    };
    assert_eq!(run(&["--check"]), Some(1));
    assert_eq!(run(&["--check", "--write"]), Some(2));
    assert_eq!(fs::read_to_string(&a).unwrap(), "key:   one\r\n");
    assert_eq!(run(&["--write"]), Some(0));
    assert_eq!(run(&["--check"]), Some(0));
    assert_eq!(fs::read_to_string(&a).unwrap(), "key: one\r\n");
    assert_eq!(fs::read_to_string(&b).unwrap(), "name: two");
    assert_eq!(
        cli()
            .arg(dir.path().join("missing"))
            .output()
            .unwrap()
            .status
            .code(),
        Some(2)
    )
}
#[test]
fn stdin() {
    for check in [false, true] {
        let mut cmd = cli();
        if check {
            cmd.arg("--check");
        }
        let mut child = cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all("label:   café\n".as_bytes())
            .unwrap();
        let result = child.wait_with_output().unwrap();
        assert_eq!(result.status.code(), Some(i32::from(check)));
        assert_eq!(
            result.stdout,
            if check { "" } else { "label: café\n" }.as_bytes()
        )
    }
}
#[test]
fn reject_ambiguous_inputs() {
    for src in [
        "a:   b\n  c: d\n",
        "{{ else }}",
        "a:   {{ .Values.x -}}",
        "{{ if .Values.x }}\nkey:  true\n{{ else }}\n{{ else }}\n{{ end }}",
        "a:   b\nfoo: >\n  {{ .Values.x }}\n",
        "{{ if .Values.x }}\nkey:  val\n{{ else }}\na: b\n  c: d\n{{ end }}",
    ] {
        assert!(chartfmt::format(src).is_err(), "{src}");
    }
}

#[test]
fn preserve_tricky_actions() {
    for s in [
        r#"{{ printf "}}" | quote }}"#,
        "{{ printf `first\n    last` }}",
        "{{- if .Values.enabled -}}\nx:  y\n{{ end }}",
        "{{/* unfinished }}",
        "{{ if .Values.flag }}\n{{ with .Values.x }}\n{{ end }}",
        "foo: |-\n  {{ .Values.x }}",
    ] {
        let src = format!("name:   demo\n{s}\n");
        assert!(chartfmt::format(&src).is_err(), "{src}");
    }
}

#[test]
fn directory_modes() {
    let dir = tempfile::tempdir().unwrap();
    let run = |flags: &[&str]| cli().args(flags).arg(dir.path()).output().unwrap();
    let missing = run(&["--check"]);
    assert_eq!(missing.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&missing.stderr).contains("templates/"));
    let absent = cli()
        .arg("--check")
        .arg(dir.path().join("absent"))
        .output()
        .unwrap();
    assert_eq!(absent.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&absent.stderr).contains("input path does not exist"));
    let root = dir.path().join("templates");
    fs::create_dir_all(root.join("nested")).unwrap();
    let file = root.join("nested/test.yml");
    fs::write(&file, "key:   x").unwrap();
    fs::write(root.join("NOTES.txt"), "ignore").unwrap();
    let preview = run(&[]);
    assert!(String::from_utf8_lossy(&preview.stdout).contains("key: x"));
    assert_eq!(run(&["--check"]).status.code(), Some(1));
    assert_eq!(fs::read_to_string(&file).unwrap(), "key:   x");
    let bad = root.join("bad.tpl");
    fs::write(&bad, "{{ bad").unwrap();
    let report = run(&["--json"]);
    assert_eq!(report.status.code(), Some(2));
    assert_eq!(report.stdout, run(&["--check", "--json"]).stdout);
    let data: serde_json::Value = serde_json::from_slice(&report.stdout).unwrap();
    assert_eq!(
        data["summary"],
        serde_json::json!({"discovered":2,"processed":1,"changed":1,"skipped":1,"partial":0,"failed":0,"clean":0})
    );
    assert_eq!(fs::read_to_string(&file).unwrap(), "key:   x");
    let result = run(&["--write"]);
    assert_eq!(result.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&result.stderr)
            .contains("2 discovered, 1 fully processed, 1 skipped")
    );
    assert_eq!(fs::read_to_string(&bad).unwrap(), "{{ bad");
    assert_eq!(fs::read_to_string(&file).unwrap(), "key: x");
}

#[test]
fn logic() {
    let s = r#"{{- $enabled := .Values.enabled }}
{{- if and $enabled (gt (int .Values.count) 1) }}
name:   one
{{- else if or (not .Values.enabled) (eq .Values.mode "test") }}
name:   two
{{- else }}
name:   three
{{- end }}
items:
{{ range .Values.groups }}
  - children:
    {{ range .items }}
      - name: {{ .name }}
    {{ end }}
{{ end }}
"#;
    let out = chartfmt::format(s).unwrap();
    assert_eq!(out, s.replace("name:   ", "name: "));
    assert_eq!(chartfmt::format(&out).unwrap(), out);
}

#[test]
fn dynamic_nodes_participate_in_validation() {
    assert!(chartfmt::format("name: {{ .Values.name }}\n  bad: nested\n").is_err());
}

#[test]
fn reports() {
    let dir = tempfile::tempdir().unwrap();
    let f = dir.path().join("app.yaml");
    let s = "kind:   Pod\nmetadata:\n  name: {{ custom . }}\n";
    fs::write(&f, s).unwrap();
    let run = |args: &[&str]| cli().args(args).arg(&f).output().unwrap();
    let report = run(&["--json", "--check", "--verbose"]);
    let body: serde_json::Value = serde_json::from_slice(&report.stdout).unwrap();
    assert_eq!(report.status.code(), Some(2));
    assert_eq!(body["summary"]["partial"], 1);
    assert_eq!(body["files"][0]["line"], 3);
    let hint = body["files"][0]["hint"].as_str().unwrap();
    assert!(hint.contains("helm template"));
    assert!(String::from_utf8_lossy(&report.stderr).contains(hint));
    let diff = run(&["--diff"]);
    assert!(String::from_utf8_lossy(&diff.stdout).contains("-kind:   Pod\n+kind: Pod"));
    assert_eq!(fs::read_to_string(&f).unwrap(), s);
    assert_eq!(run(&["--write"]).status.code(), Some(2));
    assert_eq!(fs::read_to_string(&f).unwrap(), s.replace("   Pod", " Pod"));
}

#[test]
fn yaml_error_location() {
    let report = chartfmt::analyze("kind: Pod\nname: hello\nvalue: bad: nested\n");
    assert!(report.skipped);
    assert_eq!(report.issue.unwrap().line, 3);
}

#[test]
fn pipeline_spacing_preserves_actions() {
    for action in [
        r#"required "name" .Values.name"#,
        "quote .Values.name",
        r#"(lookup "v1" "Pod" "default" "demo").metadata.name"#,
    ] {
        let expected = format!("kind: Pod\nname:    {{{{ {action} }}}}\n");
        let input = expected.replace("kind: ", "kind:    ");
        assert_eq!(chartfmt::format(&input).unwrap(), expected);
        assert_eq!(chartfmt::format(&expected).unwrap(), expected);
    }
    let input = "kind:   Pod\nlabels:\n  {{- include \"app.labels\" . |nindent 2 }}\n";
    let output = chartfmt::format(input).unwrap();
    assert_eq!(output, input.replace("   Pod", " Pod"));
    assert_eq!(chartfmt::format(&output).unwrap(), output);
}

#[test]
fn incomplete_preview_and_action_context() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("templates");
    fs::create_dir(&root).unwrap();
    let skipped = root.join("limit.yaml");
    let src = "{{- /*\nheader\n*/}}\n{{- if .Values.enabled -}}\nkind: Test\n{{- with .Values.limit -}}\nlimit: {{ . }}\n{{- end }}\n{{- end }}\n";
    fs::write(&skipped, src).unwrap();
    let preview = cli().arg(&skipped).output().unwrap();
    assert!(preview.status.success());
    assert_eq!(preview.stdout, src.as_bytes());
    let err = String::from_utf8_lossy(&preview.stderr);
    assert!(
        err.contains("INCOMPLETE PREVIEW")
            && err.contains(":6: skipped")
            && err.contains("{{- with .Values.limit -}}"),
        "{err}"
    );
    let partial = root.join("partial.yaml");
    fs::write(
        &partial,
        "kind:   Pod\nmetadata:\n  name: {{ unknown \"literal argument\" . }}\n",
    )
    .unwrap();
    let chart = cli().arg(dir.path()).output().unwrap();
    let text = String::from_utf8_lossy(&chart.stdout);
    assert!(
        chart.status.success()
            && text.contains("[INCOMPLETE: partial]")
            && text.contains("[INCOMPLETE: skipped]")
    );
    let json = cli().arg("--json").arg(&partial).output().unwrap();
    assert_eq!(json.status.code(), Some(2));
    assert!(json.stderr.is_empty());
    let report: serde_json::Value = serde_json::from_slice(&json.stdout).unwrap();
    assert_eq!(report["files"][0]["action"], "{{ unknown … . }}");
    assert_eq!(report["files"][0]["line"], 3);
    assert!(!String::from_utf8_lossy(&json.stdout).contains("literal argument"));
}
#[test]
fn chart_helper_preserves_literal_gaps() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("templates");
    fs::create_dir(&dir).unwrap();
    let path = dir.join("_helpers.tpl");
    for eol in ["\n", "\r\n"] {
        let src = "{{- define \"a\" -}}\n{{- .name }}\n{{- end }}\n*/}}\n\nSecret key\n*/}}\n   {{- define \"b\" }}\n{{- .key }}\n{{- end }}\n*/}}\n".replace('\n', eol);
        fs::write(&path, &src).unwrap();
        assert_eq!(
            cli().arg(&path).arg("--check").status().unwrap().code(),
            Some(2)
        );
        let expected = src.replace("{{- .", "  {{- .");
        for changed in [true, false] {
            let report = cli().arg(tmp.path()).arg("--json").output().unwrap();
            assert_eq!(report.status.code(), Some(2));
            let result: serde_json::Value = serde_json::from_slice(&report.stdout).unwrap();
            let file = &result["files"][0];
            assert_eq!(file["line"], 4);
            assert_eq!(file["status"], "partial");
            assert_eq!(file["changed"], changed);
            assert_eq!(
                cli()
                    .arg(tmp.path())
                    .arg("--write")
                    .output()
                    .unwrap()
                    .status
                    .code(),
                Some(2)
            );
            assert_eq!(fs::read_to_string(&path).unwrap(), expected);
        }
        let broken = format!("{src}{{{{- if .bad }} }}");
        fs::write(&path, &broken).unwrap();
        assert_eq!(
            cli()
                .arg(tmp.path())
                .arg("--write")
                .output()
                .unwrap()
                .status
                .code(),
            Some(2)
        );
        assert_eq!(fs::read_to_string(&path).unwrap(), broken);
    }
}

#[test]
fn redis_limits_require_a_line_break() {
    for fields in [
        vec!["sampleLimit"],
        vec!["targetLimit"],
        vec!["sampleLimit", "targetLimit"],
    ] {
        let mut src = String::from("spec:\n  port: 123\n");
        for field in fields {
            src.push_str(&format!("  {{{{- with .Values.metrics.podMonitor.{field} -}}}}\n  {field}: {{{{ . }}}}\n  {{{{- end }}}}\n"));
        }
        src.push_str("  enabled: true\n");
        let r = chartfmt::analyze(&src);
        assert!(r.skipped);
        assert_eq!(r.output, src);
        let issue = r.issue.unwrap();
        assert_eq!(issue.line, 3);
        assert_eq!(issue.reason, "right trim can join YAML lines");
        assert!(issue.hint().contains("-}}"));
    }
}
