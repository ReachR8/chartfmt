use std::{fs, path::Path, process::Command};
use yaml_rust2::YamlLoader;

fn render(dir: &Path, values: &str) -> String {
    let output = Command::new(std::env::var_os("HELM").unwrap_or_else(|| "helm".into()))
        .args(["template", "demo"])
        .arg(dir)
        .args(["--set", values])
        .output()
        .expect("set HELM to your helm executable");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

#[test]
#[ignore = "requires Helm"]
fn compare_manifests() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("templates")).unwrap();
    for name in [
        "Chart.yaml",
        "values.yaml",
        "templates/demo.yaml",
        "templates/_helpers.tpl",
    ] {
        fs::copy(Path::new("tests/chart").join(name), dir.path().join(name)).unwrap();
    }
    let file = dir.path().join("templates/demo.yaml");
    let src = fs::read_to_string(&file).unwrap();
    let formatted = chartfmt::format(&src).unwrap();
    assert_ne!(src, formatted);
    fs::write(&file, formatted).unwrap();
    for enabled in [true, false] {
        for extra in [true, false] {
            let values = format!("enabled={enabled},extra={extra},title=blue: #1");
            let before = render(Path::new("tests/chart"), &values);
            let after = render(dir.path(), &values);
            let docs = YamlLoader::load_from_str(&before).unwrap();
            assert_eq!(docs.len(), 1);
            assert_eq!(docs[0]["metadata"]["labels"]["app"].as_str(), Some("demo"));
            assert_eq!(
                docs[0]["metadata"]["annotations"]["owner"].as_str(),
                Some("team")
            );
            let data = &docs[0]["data"];
            assert_eq!(data["title"].as_str(), Some("blue: #1"));
            assert_eq!(data["nested"].as_str().is_some(), enabled && extra);
            assert_eq!(data["extra"].as_str().is_some(), extra);
            assert_eq!(
                data["mode"].as_str(),
                Some(if enabled { "enabled" } else { "disabled" })
            );
            assert_eq!(docs, YamlLoader::load_from_str(&after).unwrap());
        }
    }
}

#[test]
#[ignore = "requires Helm"]
fn loops() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("templates")).unwrap();
    fs::copy("tests/chart/Chart.yaml", dir.path().join("Chart.yaml")).unwrap();
    let src = include_str!("fixtures/format/loops.in.yaml");
    let path = dir.path().join("templates/pod.yaml");
    for (n, args) in [
        "apps=null",
        "apps[0].name=alpha,labels.team=one",
        "apps[0].name=alpha,apps[1].name=beta,labels.team=two",
    ]
    .iter()
    .enumerate()
    {
        fs::write(&path, src).unwrap();
        let before = render(dir.path(), args);
        fs::write(&path, chartfmt::format(src).unwrap()).unwrap();
        let after = render(dir.path(), args);
        let docs = YamlLoader::load_from_str(&before).unwrap();
        assert_eq!(docs[0]["spec"]["containers"].as_vec().unwrap().len(), n + 1);
        assert_eq!(docs, YamlLoader::load_from_str(&after).unwrap());
    }
}

#[test]
#[ignore = "requires Helm"]
fn variables_and_branches() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("templates")).unwrap();
    fs::copy("tests/chart/Chart.yaml", root.join("Chart.yaml")).unwrap();
    let path = root.join("templates/app.yaml");
    let source = r#"{{- $flag := .Values.enabled -}}
apiVersion:   v1
kind:   ConfigMap
metadata:
  name: "{{ .Release.Name }}-{{ .Values.suffix }}"
data:
  {{- if and $flag (gt (int .Values.count) 1) }}
  mode:   "large"
  {{- else if ne .Values.suffix "default" }}
  mode:   "small"
  {{- else }}
  mode:   "default"
  {{- end }}
"#;
    let out = chartfmt::format(source).unwrap();
    assert_ne!(source, out);
    for (values, expected) in [
        ("enabled=true,count=2,suffix=blue", "large"),
        ("enabled=true,count=1,suffix=green", "small"),
        ("enabled=false,count=2,suffix=default", "default"),
    ] {
        fs::write(&path, source).unwrap();
        let original = YamlLoader::load_from_str(&render(root, values)).unwrap();
        assert_eq!(original[0]["data"]["mode"].as_str(), Some(expected));
        fs::write(&path, &out).unwrap();
        assert_eq!(
            original,
            YamlLoader::load_from_str(&render(root, values)).unwrap()
        );
    }
}

#[test]
#[ignore = "requires Helm"]
fn inline_values() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("templates")).unwrap();
    fs::copy("tests/chart/Chart.yaml", root.join("Chart.yaml")).unwrap();
    fs::write(
        root.join("templates/_helpers.tpl"),
        r#"{{ define "app.name" }}demo{{ end }}"#,
    )
    .unwrap();
    let file = root.join("templates/demo.yaml");
    let input = include_str!("fixtures/format/inline.in.yaml");
    let out = chartfmt::format(input).unwrap();
    for secret in [false, true] {
        for debug in [false, true] {
            for mode in ["default", "blue"] {
                let args = format!("secretConfig={secret},debug={debug},mode={mode}");
                fs::write(&file, input).unwrap();
                let before = YamlLoader::load_from_str(&render(root, &args)).unwrap();
                assert_eq!(
                    before[0]["args"].as_vec().unwrap().len(),
                    1 + usize::from(debug)
                );
                assert_eq!(
                    before[0]["kind"].as_str(),
                    Some(if secret { "Secret" } else { "ConfigMap" })
                );
                fs::write(&file, &out).unwrap();
                assert_eq!(
                    before,
                    YamlLoader::load_from_str(&render(root, &args)).unwrap()
                );
            }
        }
    }
}

#[test]
#[ignore = "requires Helm"]
fn multiline_and_helpers() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("templates")).unwrap();
    fs::copy("tests/chart/Chart.yaml", root.join("Chart.yaml")).unwrap();
    let templates = [
        (
            "_helpers.tpl",
            r#"{{- define "demo.labels" -}}
{{- if .Values.enabled }}
team: blue
{{- else }}
team: green
{{- end }}
{{- end -}}
"#,
        ),
        (
            "service.yaml",
            include_str!("fixtures/format/multiline.in.yaml"),
        ),
    ];
    for args in [
        "enabled=false",
        "enabled=true,labels.app=demo",
        "enabled=true,labels.team=changed",
    ] {
        for (file, src) in templates {
            fs::write(root.join("templates").join(file), src).unwrap()
        }
        let before = YamlLoader::load_from_str(&render(root, args)).unwrap();
        assert!(before[0]["metadata"]["labels"]["team"].as_str().is_some());
        for (file, src) in templates {
            let formatted = chartfmt::format(src).unwrap();
            assert_ne!(src, formatted);
            fs::write(root.join("templates").join(file), formatted).unwrap();
        }
        assert_eq!(
            before,
            YamlLoader::load_from_str(&render(root, args)).unwrap()
        );
    }
}

#[test]
#[ignore = "requires Helm"]
fn map_entries() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("templates")).unwrap();
    fs::copy("tests/chart/Chart.yaml", root.join("Chart.yaml")).unwrap();
    let file = root.join("templates/demo.yaml");
    let input = include_str!("fixtures/format/map.in.yaml");
    let out = chartfmt::format(input).unwrap();
    for (n, args) in [
        "annotations=null",
        "annotations.team=blue",
        "annotations.team=green,annotations.title=abc: #1",
    ]
    .iter()
    .enumerate()
    {
        fs::write(&file, input).unwrap();
        let before = YamlLoader::load_from_str(&render(root, args)).unwrap();
        assert_eq!(
            before[0]["metadata"]["annotations"]
                .as_hash()
                .map_or(0, |h| h.len()),
            n
        );
        fs::write(&file, &out).unwrap();
        assert_eq!(
            before,
            YamlLoader::load_from_str(&render(root, args)).unwrap()
        );
    }
}

#[test]
#[ignore = "requires Helm"]
fn configurable_indent_and_helpers() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("templates")).unwrap();
    fs::copy("tests/chart/Chart.yaml", root.join("Chart.yaml")).unwrap();
    fs::write(
        root.join("templates/_helpers.tpl"),
        "{{- define \"extra\" -}}{{- if .Values.enabled }}\nsecond: ok{{- end }}{{- end }}",
    )
    .unwrap();
    let path = root.join("templates/config.yaml");
    let config = chartfmt::Config::parse(r#"{"indent_size":4}"#).unwrap();
    for src in [
        r#"apiVersion:   v1
kind: ConfigMap
metadata:
       name: {{ .Values.name | quote }}
data:
       title: {{ .Values.name | quote }}
"#,
        r#"apiVersion:   v1
kind: ConfigMap
metadata:
  name: test
  labels: {{- toYaml .Values.labels | nindent 4 }}
data:
  first: value
  {{- include "extra" . | indent 2 }}
  {{- if semverCompare ">=1.20.0-0" .Capabilities.KubeVersion.Version }}
  title: {{ .Values.name | b64enc | quote }}
  {{- end }}
"#,
    ] {
        let out = chartfmt::format_with(src, &config).unwrap();
        assert_ne!(out, src);
        assert_eq!(chartfmt::format_with(&out, &config).unwrap(), out);
        for args in [
            "name=one,enabled=false,labels.team=blue",
            "name=two,enabled=true,labels.team=green",
        ] {
            fs::write(&path, src).unwrap();
            let before = YamlLoader::load_from_str(&render(root, args)).unwrap();
            fs::write(&path, &out).unwrap();
            assert_eq!(
                before,
                YamlLoader::load_from_str(&render(root, args)).unwrap()
            );
        }
    }
}

#[test]
#[ignore = "requires Helm"]
fn nested_indent_outputs() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("templates")).unwrap();
    fs::copy("tests/chart/Chart.yaml", root.join("Chart.yaml")).unwrap();
    fs::write(
        root.join("templates/_helpers.tpl"),
        r#"{{- define "extra" -}}{{ if .Values.enabled }}
team: blue
env: dev{{ else if .Values.inline }}demo{{ end }}{{- end }}"#,
    )
    .unwrap();
    let src = r#"apiVersion:   v1
kind: ConfigMap
metadata:
  name: demo
data:
  field:
    {{- include "extra" . | indent 4 }}
  next: value
"#;
    let out = chartfmt::format(src).unwrap();
    assert_eq!(out, src.replace("   v1", " v1"));
    let path = root.join("templates/demo.yaml");
    for args in ["enabled=false", "enabled=true", "inline=true"] {
        fs::write(&path, src).unwrap();
        let before = render(root, args);
        fs::write(&path, &out).unwrap();
        assert_eq!(
            YamlLoader::load_from_str(&before).unwrap(),
            YamlLoader::load_from_str(&render(root, args)).unwrap()
        );
    }
}

#[test]
#[ignore = "requires Helm"]
fn independent_optional_fields() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("templates")).unwrap();
    fs::copy("tests/chart/Chart.yaml", root.join("Chart.yaml")).unwrap();
    let mut src =
        String::from("apiVersion:   v1\nkind:   Example\nmetadata:\n  name: test\ndata:\n");
    for i in 0..14 {
        src.push_str(&format!(
            "{{{{- if .Values.flag{i} }}}}\n  key{i}:   value\n{{{{- end }}}}\n"
        ));
    }
    src.push_str("{{- with .Values.extra }}\n  extra:\n    {{- toYaml . | nindent 4 }}\n{{- end }}\n  final:   done\n");
    let out = chartfmt::format(&src).unwrap();
    assert_eq!(out, src.replace(":   ", ": "));
    assert_eq!(chartfmt::format(&out).unwrap(), out);
    let path = root.join("templates/demo.yaml");
    for mask in [0, 1, 0x1555, 0x2000, 0x3fff] {
        let mut args = (0..14)
            .map(|i| format!("flag{i}={}", mask & (1 << i) != 0))
            .collect::<Vec<_>>()
            .join(",");
        if mask & 1 != 0 {
            args.push_str(",extra.key=value")
        }
        fs::write(&path, &src).unwrap();
        let before = render(root, &args);
        fs::write(&path, &out).unwrap();
        assert_eq!(
            YamlLoader::load_from_str(&before).unwrap(),
            YamlLoader::load_from_str(&render(root, &args)).unwrap()
        );
    }
}

#[test]
#[ignore = "requires Helm"]
fn leading_trim_and_function_values() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("templates")).unwrap();
    fs::copy("tests/chart/Chart.yaml", root.join("Chart.yaml")).unwrap();
    let path = root.join("templates/demo.yaml");
    for src in [
        r#"{{- if .Values.enabled -}}
# generated settings
apiVersion:   v1
kind: ConfigMap
metadata:
  name: example
data:
  encoded: {{ b64enc .Values.message }}
  description:   Wrapped words
    continued here
  enabled: "{{ or .Values.first .Values.second }}"
  both: "{{ and .Values.first .Values.second }}"
{{- end }}
"#,
        r#"{{- if .Values.enabled -}}
---
apiVersion:   v1
kind: ConfigMap
metadata:
  name: example
data:
  {{- $items := .Values.items | fromYamlArray }}
  {{- range $key, $value := (join "," $items) | split "," }}
  {{ $key }}: {{ . | quote }}
  {{- end }}
{{- end }}
"#,
    ] {
        let out = chartfmt::format(src).unwrap();
        assert_eq!(out, src.replace(":   ", ": "));
        assert_eq!(chartfmt::format(&out).unwrap(), out);
        for args in [
            "enabled=false",
            "enabled=true,message=hello,first=true,second=false,items=[one]",
            "enabled=true,message=world,first=false,second=true,items=[two]",
        ] {
            fs::write(&path, src).unwrap();
            let before = render(root, args);
            fs::write(&path, &out).unwrap();
            assert_eq!(
                YamlLoader::load_from_str(&before).unwrap(),
                YamlLoader::load_from_str(&render(root, args)).unwrap()
            );
        }
    }
}

#[test]
#[ignore = "requires Helm"]
fn generated_documents_and_block_keys() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("templates")).unwrap();
    fs::copy("tests/chart/Chart.yaml", root.join("Chart.yaml")).unwrap();
    let path = root.join("templates/demo.yaml");
    for src in [
        r#"apiVersion:   v1
kind: ConfigMap
metadata:
  name: demo
data:
  {{ .Values.filename }}: |-
    keep:    literal
    name: {{ lower .Values.name }}
  {{- range $key, $value := .Values.files }}
  {{ $key }}.yaml: |
    {{- $value | nindent 4 }}
  {{- end }}
  config: |
    {{- required "config missing" .Values.settings | toRawJson | nindent 4 }}
"#,
        r#"{{ range .Values.extra }}
---
{{- if typeIs "string" . }}
{{ tpl . $ }}
{{ else }}
{{ tpl (. | toYaml) $ }}
{{- end }}
{{ end }}
"#,
    ] {
        let out = chartfmt::format(src).unwrap();
        assert_eq!(out, src.replace("   v1", " v1"));
        assert_eq!(chartfmt::format(&out).unwrap(), out);
        for values in [
            "files: {}\nextra: []",
            r#"files:
  first: |-
    nested:   one
    another: two
  second: hello
extra:
  - |
    apiVersion: v1
    kind: ConfigMap
    metadata:
      name: {{ lower .Values.name }}
  - apiVersion: v1
    kind: ConfigMap
    metadata:
      name: second"#,
        ] {
            fs::write(
                root.join("values.yaml"),
                format!("filename: demo.txt\nname: EXAMPLE\nsettings: {{mode: demo}}\n{values}\n"),
            )
            .unwrap();
            fs::write(&path, src).unwrap();
            let before = render(root, "enabled=true");
            fs::write(&path, &out).unwrap();
            let after = render(root, "enabled=true");
            assert_eq!(
                YamlLoader::load_from_str(&before).unwrap(),
                YamlLoader::load_from_str(&after).unwrap()
            );
            if values.contains("second") {
                assert!(before.contains("second"));
            }
        }
    }
}
#[test]
#[ignore = "requires Helm"]
fn generated_sequence_and_data() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    fs::create_dir(root.join("templates")).unwrap();
    fs::copy("tests/chart/Chart.yaml", root.join("Chart.yaml")).unwrap();
    let src = r#"apiVersion:   v1
kind: Example
metadata:
  name: probe
spec:
  ports:
    - port: 80
    {{- with .Values.ports }}
    {{- toYaml . | nindent 4 }}
    {{- end }}
  data:
    {{ .Values.key }}: {{ .Values.value | quote }}
    {{- range $key, $value := .Values.other }}
    {{ $key }}: {{ $value | b64enc }}
    {{- end }}
"#;
    let out = chartfmt::format(src).unwrap();
    assert_eq!(out, src.replace("   v1", " v1"));
    assert_eq!(chartfmt::format(&out).unwrap(), out);
    for args in [
        "key=first,value=hello",
        "key=first,value=hello,ports[0].port=443,other.second=world",
    ] {
        let path = root.join("templates/demo.yaml");
        fs::write(&path, src).unwrap();
        let before = render(root, args);
        fs::write(&path, &out).unwrap();
        assert_eq!(
            YamlLoader::load_from_str(&before).unwrap(),
            YamlLoader::load_from_str(&render(root, args)).unwrap()
        );
    }
}
#[test]
#[ignore = "requires Helm"]
fn conditional_keys_and_rendered_annotations() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("templates")).unwrap();
    fs::copy("tests/chart/Chart.yaml", root.join("Chart.yaml")).unwrap();
    let path = root.join("templates/demo.yaml");
    let src = r#"apiVersion:   v1
kind: ConfigMap
metadata:
  name: demo
  annotations:
    {{- range $k, $v := .Values.annotations }}
      {{- $value := $v | quote }}
      {{- printf "%s: %s" (tpl $k $) (tpl $value $) | nindent 4 }}
    {{- end }}
{{ if .Values.secret -}} stringData: {{- else -}} data: {{- end }}
  title: "{{ if .Values.first }}one{{ else if .Values.second }}two{{ else }}fallback{{ end }}"
  {{ if .Values.enabled -}}
  extra:   "yes"
  {{ end }}
"#;
    let out = chartfmt::format(src).unwrap();
    assert_eq!(
        out,
        src.replace("   v1", " v1")
            .replace("   \"yes\"", " \"yes\"")
    );
    assert_eq!(chartfmt::format(&out).unwrap(), out);
    for args in [
        "enabled=false",
        "enabled=true,first=true,annotations.team=one",
        "second=true,secret=true,annotations.owner=someone,annotations.team=two",
    ] {
        fs::write(&path, src).unwrap();
        let before = render(root, args);
        fs::write(&path, &out).unwrap();
        assert_eq!(
            YamlLoader::load_from_str(&before).unwrap(),
            YamlLoader::load_from_str(&render(root, args)).unwrap()
        );
    }
}

const REGISTRY_ACL: &str = r#"{{- /*
preserve this header
*/}}
{{- if and .Values.invalid .Values.other -}}
{{ fail (printf "incompatible values") }}
{{- end -}}
apiVersion:   v1
kind: ConfigMap
metadata:
  name: demo
data:
  image: "{{ with .Values.registry }}{{ . }}/{{ end }}{{ .Values.repo }}:{{ .Values.tag | default .Chart.AppVersion }}"
  port: {{ coalesce
      .Values.port 8080 | quote }}
  users.acl: |-
    user default {{ if .Values.password }}>{{ .Values.password }}{{ else }}nopass{{ end }}
    {{- range .Values.users }}
    user {{ . }} on
    {{- end }}
"#;

#[test]
fn registry_and_acl_layout() {
    for src in [REGISTRY_ACL.to_owned(), REGISTRY_ACL.replace('\n', "\r\n")] {
        let out = chartfmt::format(&src).unwrap();
        assert_eq!(out, src.replace("   v1", " v1"));
        assert_eq!(chartfmt::format(&out).unwrap(), out);
    }
    assert!(chartfmt::format(&REGISTRY_ACL.replace("{{ end }}", "")).is_err());
    let bad = "{{- /*\nheader\n*/}}\nkey: {{ unknown . }}\n";
    assert_eq!(chartfmt::analyze(bad).issue.unwrap().line, 4);
}

#[test]
#[ignore = "requires Helm"]
fn registry_and_acl_manifests() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("templates")).unwrap();
    fs::copy("tests/chart/Chart.yaml", root.join("Chart.yaml")).unwrap();
    let path = root.join("templates/demo.yaml");
    for values in [
        "repo=app,tag=test",
        "registry=localhost,repo=app,port=9090,password=test,users={one,two}",
    ] {
        fs::write(&path, REGISTRY_ACL).unwrap();
        let before = render(root, values);
        fs::write(&path, chartfmt::format(REGISTRY_ACL).unwrap()).unwrap();
        assert_eq!(
            YamlLoader::load_from_str(&before).unwrap(),
            YamlLoader::load_from_str(&render(root, values)).unwrap()
        );
    }
}

const REPEATED_DOCS: &str = r#"{{- range.Values.names }}
apiVersion:    v1
kind: ConfigMap
metadata:
  name: {{ . }}
data:
  script: |-
    start
{{- if $.Values.enabled }}
    echo {{ . }}
{{- else }}
    skip
{{- end }}
    done
---
{{- end }}
{{- with.Values.extra }}
apiVersion:   v1
kind: ConfigMap
metadata:
  name: {{ . }}
---
{{- end }}
"#;

#[test]
fn document_loop_boundaries() {
    for src in [
        REPEATED_DOCS.to_owned(),
        REPEATED_DOCS.replace('\n', "\r\n"),
    ] {
        let expected = src
            .replace("apiVersion:    v1", "apiVersion: v1")
            .replace("apiVersion:   v1", "apiVersion: v1");
        let out = chartfmt::format(&src).unwrap();
        assert_eq!(out, expected);
        assert_eq!(chartfmt::format(&out).unwrap(), out);
    }
    for bad in [
        REPEATED_DOCS.replace("---\n", ""),
        format!("kind: Service\n{REPEATED_DOCS}"),
        REPEATED_DOCS.replace("{{- end }}\n    done", "    done"),
    ] {
        assert!(chartfmt::format(&bad).is_err());
    }
}

#[test]
#[ignore = "requires Helm"]
fn compact_controls_and_repeated_documents() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("templates")).unwrap();
    fs::copy("tests/chart/Chart.yaml", root.join("Chart.yaml")).unwrap();
    let path = root.join("templates/demo.yaml");
    for (values, count) in [
        ("enabled=false", 0),
        ("names={one},enabled=false", 1),
        ("names={one,two},enabled=true,extra=third", 3),
    ] {
        fs::write(&path, REPEATED_DOCS).unwrap();
        let before = YamlLoader::load_from_str(&render(root, values)).unwrap();
        assert_eq!(before.len(), count);
        fs::write(&path, chartfmt::format(REPEATED_DOCS).unwrap()).unwrap();
        assert_eq!(
            before,
            YamlLoader::load_from_str(&render(root, values)).unwrap()
        );
    }
}

const MONITOR: &str = r#"apiVersion:   v1
kind: ConfigMap
metadata:
  name: demo
data:
  script: |-
    ready
    {{ if .Values.enabled -}}
    echo {{ sub .Values.timeout 1 }}
    {{- end }}
    done
  {{- range $name, $port := .Values.ports }}
  "{{ $name }}-port": "{{ $port }}"
  {{- end }}
---
apiVersion: monitoring.coreos.com/v1
kind: ServiceMonitor
metadata:
  name: demo
spec:
  params:
    {{- range $key, $values := .Values.params }}
    {{ $key }}:
      {{- range $values }}
      - {{ . | quote }}
      {{- end }}
    {{- end }}
"#;

#[test]
fn bound_keys_and_trim_boundaries() {
    let expected = MONITOR.replace("   v1", " v1");
    assert_eq!(chartfmt::format(MONITOR).unwrap(), expected);
    assert_eq!(chartfmt::format(&expected).unwrap(), expected);
    for src in [
        MONITOR.replace("{{ $key }}:", "{{ $unbound }}:"),
        MONITOR.replace("-port\":", "-port\": hidden:"),
        MONITOR.replace("{{- end }}\n    done", "{{- end -}}\n  sibling: value"),
    ] {
        assert!(chartfmt::format(&src).is_err(), "{src}");
    }
    let unsafe_trim = "{{- /*\nlicense\n*/}}\n{{- if .Values.enabled }}\nkind:   Pod\n{{- with .Values.limit -}}\nlimit: {{ . }}\n{{- end }}\n{{- end }}\n";
    let report = chartfmt::analyze(unsafe_trim);
    assert!(report.skipped);
    assert_eq!(report.output, unsafe_trim);
    assert_eq!(report.issue.unwrap().line, 6);
}

#[test]
#[ignore = "requires Helm"]
fn nested_monitor_params_and_script() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("templates")).unwrap();
    fs::copy("tests/chart/Chart.yaml", root.join("Chart.yaml")).unwrap();
    let path = root.join("templates/demo.yaml");
    for values in [
        "enabled=false",
        "enabled=true,timeout=20,ports.http=80,ports.https=443,params.module={a,b},params.target={host}",
    ] {
        fs::write(&path, MONITOR).unwrap();
        let before = YamlLoader::load_from_str(&render(root, values)).unwrap();
        assert_eq!(before.len(), 2);
        fs::write(&path, chartfmt::format(MONITOR).unwrap()).unwrap();
        assert_eq!(
            before,
            YamlLoader::load_from_str(&render(root, values)).unwrap()
        );
    }
}

const GENERATED_ENTRIES: &str = r#"apiVersion:    v1
kind: Secret
metadata:
  name: demo
stringData:
{{- range $key, $value := .Values.entries }}
{{- $key | nindent 2 }}: |
  {{- $value | nindent 4 }}
{{- end }}
---
apiVersion: v1
kind: Pod
metadata:
  name: demo
spec:
  containers:
    - name: main
      image: test
    {{- range .Values.extra }}
    - {{- toYaml . | nindent 6 }}
    {{- end }}
"#;

#[test]
fn generated_key_and_list_boundaries() {
    let expected = GENERATED_ENTRIES.replace("    v1", " v1");
    assert_eq!(chartfmt::format(GENERATED_ENTRIES).unwrap(), expected);
    assert_eq!(chartfmt::format(&expected).unwrap(), expected);
    for bad in [
        GENERATED_ENTRIES.replace("$key |", "$unknown |"),
        GENERATED_ENTRIES.replace("nindent 2", "nindent 0"),
        GENERATED_ENTRIES.replace("nindent 6", "nindent 4"),
        GENERATED_ENTRIES.replace("nindent 6 }}", "nindent 6 }} extra"),
    ] {
        assert!(chartfmt::format(&bad).is_err(), "{bad}");
    }
}

#[test]
#[ignore = "requires Helm"]
fn generated_keys_and_sidecars() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("templates")).unwrap();
    fs::copy("tests/chart/Chart.yaml", root.join("Chart.yaml")).unwrap();
    let path = root.join("templates/demo.yaml");
    for values in [
        "enabled=false",
        "entries.first=alpha,entries.second=beta,extra[0].name=probe,extra[0].image=test",
    ] {
        fs::write(&path, GENERATED_ENTRIES).unwrap();
        let before = YamlLoader::load_from_str(&render(root, values)).unwrap();
        assert_eq!(before.len(), 2);
        fs::write(&path, chartfmt::format(GENERATED_ENTRIES).unwrap()).unwrap();
        assert_eq!(
            before,
            YamlLoader::load_from_str(&render(root, values)).unwrap()
        );
    }
}

const PROXY: &str = r#"apiVersion:   v1
kind: ConfigMap
metadata:
  name: demo
  annotations:
    {{ include "demo.annotation" . }}
data:
  {{ template "demo.key" . }}: |
    [client]
    host={{ .Values.host }}
    {{- range $param := .Values.params }}
    {{ $param }}
    {{- end }}
    {{- if .Values.enabled -}}
    {{- template "demo.more" . -}}
    {{- end -}}
"#;
const ARGS: &str = r#"apiVersion:   v1
kind: Pod
metadata:
  name: demo
spec:
  containers:
    - name: demo
      args: ["{{ .Values.host }}:{{ .Values.port }}"
             ,"--health-check"
             {{- if .Values.enabled }}
             ,"--private-ip"
             {{- end }}
             ]
"#;

#[test]
fn conditional_argument_boundaries() {
    for src in [ARGS.to_owned(), ARGS.replace('\n', "\r\n")] {
        let expected = src.replace("   v1", " v1");
        assert_eq!(chartfmt::format(&src).unwrap(), expected);
        assert_eq!(chartfmt::format(&expected).unwrap(), expected);
    }
    for src in [
        ARGS.replace(",\"--private", "\"--private"),
        ARGS.replace("]\n", ""),
        ARGS.replace("{{- end }}", "{{- end -}}"),
    ] {
        assert!(chartfmt::format(&src).is_err(), "{src}");
    }
    let extra = "{{- range .Values.extra }}\n---\n{{ tpl . $ }}\n{{- end }}\n\n";
    assert_eq!(chartfmt::format(extra).unwrap(), extra);
    assert!(chartfmt::format(&format!("{extra}other: value")).is_err());
}

#[test]
#[ignore = "requires Helm"]
fn config_block_and_conditional_args() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("templates")).unwrap();
    fs::copy("tests/chart/Chart.yaml", root.join("Chart.yaml")).unwrap();
    fs::write(
        root.join("templates/_helpers.tpl"),
        r#"{{ define "demo.key" }}my.cnf{{ end }}
{{ define "demo.annotation" }}owner: demo{{ end }}
{{ define "demo.more" }}
    more=true{{ end }}"#,
    )
    .unwrap();
    let path = root.join("templates/demo.yaml");
    for src in [ARGS, PROXY] {
        let out = chartfmt::format(src).unwrap();
        assert_eq!(out, src.replace("   v1", " v1"));
        for opts in [
            "enabled=false,host=demo,port=80",
            "enabled=true,host=demo,port=90,params={a,b}",
        ] {
            fs::write(&path, src).unwrap();
            let before = YamlLoader::load_from_str(&render(root, opts)).unwrap();
            assert_eq!(before.len(), 1);
            fs::write(&path, &out).unwrap();
            assert_eq!(
                before,
                YamlLoader::load_from_str(&render(root, opts)).unwrap()
            );
        }
    }
}

#[test]
#[ignore = "requires Helm"]
fn range_else_and_trimmed_mapping() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("templates")).unwrap();
    fs::copy("tests/chart/Chart.yaml", root.join("Chart.yaml")).unwrap();
    let file = root.join("templates/demo.yaml");
    let src = "apiVersion:   v1\nkind: Pod\nspec:\n  containers:\n  {{- range .Values.apps }}\n  - {{ . | toYaml | indent 4 | trim }}\n    image:    demo\n  {{- else }}\n  - name:   fallback\n    image:   busybox\n  {{- end }}\n";
    let out = chartfmt::format(src).unwrap();
    assert_ne!(src, out);
    assert_eq!(chartfmt::format(&out).unwrap(), out);
    for values in [
        "apps=null",
        "apps[0].name=one",
        "apps[0].name=one,apps[1].name=two",
    ] {
        fs::write(&file, src).unwrap();
        let before = YamlLoader::load_from_str(&render(root, values)).unwrap();
        fs::write(&file, &out).unwrap();
        assert_eq!(
            before,
            YamlLoader::load_from_str(&render(root, values)).unwrap()
        );
    }
}

#[test]
#[ignore = "requires Helm"]
fn guarded_range() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("templates")).unwrap();
    fs::copy("tests/chart/Chart.yaml", root.join("Chart.yaml")).unwrap();
    let path = root.join("templates/items.yaml");
    let input = "apiVersion:   v1\r\nkind: List\r\nitems:\r\n{{- range $i, $app := .Values.items }}\r\n{{- if not $app }}\r\n{{- continue }}\r\n{{- end }}\r\n  - name: {{ $app | quote }}\r\n{{- end }}\r\n";
    let output = chartfmt::format(input).unwrap();
    assert_eq!(output, input.replace("apiVersion:   ", "apiVersion: "));
    assert_eq!(chartfmt::format(&output).unwrap(), output);
    for values in [
        "unused=true",
        "items[0]=false",
        "items[0]=first,items[1]=false,items[2]=third",
    ] {
        fs::write(&path, input).unwrap();
        let before = render(root, values);
        fs::write(&path, &output).unwrap();
        assert_eq!(
            YamlLoader::load_from_str(&before).unwrap(),
            YamlLoader::load_from_str(&render(root, values)).unwrap()
        );
    }
}
