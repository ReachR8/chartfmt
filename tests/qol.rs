use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Stdio},
};

fn cli() -> Command {
    Command::new(env!("CARGO_BIN_EXE_chartfmt"))
}

fn stdin(args: &[&str], input: &str, dir: Option<&Path>) -> std::process::Output {
    let mut cmd = cli();
    cmd.args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(dir) = dir {
        cmd.current_dir(dir);
    }
    let mut child = cmd.spawn().unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

fn chart(root: &Path) {
    fs::create_dir_all(root.join("templates")).unwrap();
    fs::write(
        root.join("Chart.yaml"),
        "apiVersion: v2\nname: demo\nversion: 1.0.0\n",
    )
    .unwrap();
}

#[test]
fn flag_equals_value_forms() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    chart(root);
    fs::write(root.join("templates/a.yaml"), "kind:   Pod\n").unwrap();
    fs::write(root.join("settings.toml"), "indent_size = 4\n").unwrap();
    let file = root.join("templates/a.yaml");
    let spaced = cli()
        .args(["--check", "--jobs", "1", "--color", "never", "--config"])
        .arg(root.join("settings.toml"))
        .arg(&file)
        .output()
        .unwrap();
    let equals = cli()
        .args([
            "--check",
            "--jobs=1",
            "--color=never",
            &format!("--config={}", root.join("settings.toml").display()),
        ])
        .arg(&file)
        .output()
        .unwrap();
    assert_eq!(spaced.status.code(), equals.status.code());
    assert_eq!(spaced.stderr, equals.stderr);
    let help = cli().arg("--help").output().unwrap();
    let text = String::from_utf8_lossy(&help.stdout);
    assert!(text.contains("--stdin-filepath PATH"));
    assert!(!text.contains("\\n--diff"));
    assert_eq!(
        cli()
            .args(["--jobs=0", "--check"])
            .arg(&file)
            .output()
            .unwrap()
            .status
            .code(),
        Some(2)
    );
    fs::write(root.join(".chartfmt.toml"), "indent_size = 2\n").unwrap();
    let doctor = cli()
        .arg(format!("--doctor={}", root.display()))
        .output()
        .unwrap();
    assert!(doctor.status.success());
    let info = String::from_utf8_lossy(&doctor.stdout);
    assert!(info.contains("indent_size: 2"));
    assert!(info.contains("Exclude: none"));
    assert!(!info.contains("Config {"));
}

#[test]
fn stdin_filepath_uses_config_exclude_and_file_kind() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    chart(root);
    fs::create_dir_all(root.join("nested")).unwrap();
    fs::write(root.join("nested/.chartfmt.toml"), "indent_size = 4\n").unwrap();
    let nested = root.join("nested/templates");
    fs::create_dir_all(&nested).unwrap();
    fs::write(nested.join("demo.yaml"), "kind:    ConfigMap\n").unwrap();
    let preview = stdin(
        &[
            "--stdin-filepath",
            nested.join("demo.yaml").to_str().unwrap(),
            "-",
        ],
        "metadata:\n       name:   demo\n",
        Some(root),
    );
    assert!(preview.status.success(), "{:?}", preview.stderr);
    assert_eq!(preview.stdout, b"metadata:\n    name: demo\n");

    fs::write(
        root.join(".chartfmt.toml"),
        "exclude = ['templates/skip.yaml']\n",
    )
    .unwrap();
    fs::write(root.join("templates/skip.yaml"), "kind:    Pod\n").unwrap();
    let excluded = stdin(
        &[
            "--check",
            "--json",
            &format!(
                "--stdin-filepath={}",
                root.join("templates/skip.yaml").display()
            ),
        ],
        "kind:    Pod\n",
        Some(root),
    );
    assert_eq!(excluded.status.code(), Some(0));
    let report: Value = serde_json::from_slice(&excluded.stdout).unwrap();
    assert_eq!(report["files"][0]["status"], "excluded");

    fs::write(root.join("values.yaml"), "replicaCount:    1\n").unwrap();
    let values = stdin(
        &[
            "--stdin-filepath",
            root.join("values.yaml").to_str().unwrap(),
            "-",
        ],
        "replicaCount:    1\n",
        Some(root),
    );
    assert_eq!(values.stdout, b"replicaCount: 1\n");

    let helper_src = "{{- define \"a\" -}}\n{{- .name }}\n{{- end }}\n*/}}\n\nSecret key\n*/}}\n   {{- define \"b\" }}\n{{- .key }}\n{{- end }}\n*/}}\n";
    fs::write(root.join("templates/_helpers.tpl"), helper_src).unwrap();
    let helper = stdin(
        &[
            "--check",
            "--json",
            "--stdin-filepath",
            root.join("templates/_helpers.tpl").to_str().unwrap(),
            "-",
        ],
        helper_src,
        Some(root),
    );
    assert_eq!(helper.status.code(), Some(2));
    let report: Value = serde_json::from_slice(&helper.stdout).unwrap();
    assert_eq!(report["files"][0]["status"], "partial");
}

#[test]
fn doctor_prints_exclude_globs() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    chart(root);
    fs::write(
        root.join(".chartfmt.toml"),
        "indent_size = 3\nexclude = [\"templates/generated/**\"]\n",
    )
    .unwrap();
    let doctor = cli()
        .args(["--doctor", root.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(doctor.status.success());
    let info = String::from_utf8_lossy(&doctor.stdout);
    assert!(info.contains("indent_size: 3"));
    assert!(info.contains("helper_indent_size: 2"));
    assert!(info.contains("partial_writes: true"));
    assert!(info.contains("Exclude:"));
    assert!(info.contains("templates/generated/**"));
    assert!(!info.contains("Settings: Config"));
}

#[test]
fn lsp_loads_sibling_template_helpers() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    chart(root);
    let def = "{{- define \"demo.labels\" -}}\n  {{- if .Values.enabled }}\n  flag: true\n  {{- end }}\n{{- end -}}\n";
    fs::write(root.join("templates/_helpers.tpl"), def).unwrap();
    let src = "kind:   ConfigMap\ndata:\n  {{- template \"demo.labels\" . }}\n  other:    safe\n";
    let file = root.join("templates/demo.yaml");
    fs::write(&file, src).unwrap();
    // Canonicalize so the path is absolute, then convert with Url::from_file_path.
    // format!("file://{}", canonicalize().display()) is invalid on Windows because
    // canonicalize returns a \\?\ prefix that Url::to_file_path cannot parse.
    let canonical = file.canonicalize().unwrap();
    let uri = url::Url::from_file_path(&canonical)
        .unwrap_or_else(|_| panic!("file URI for {}", canonical.display()))
        .to_string();
    assert!(uri.starts_with("file:"));
    assert!(!uri.contains(r"\\?\"));
    let mut server = cli()
        .args(["--lsp"])
        .current_dir(root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = server.stdin.take().unwrap();
    let doc = json!({"uri": uri, "languageId": "helm", "version": 1, "text": src});
    for mut msg in [
        json!({"id":1,"method":"initialize"}),
        json!({"method":"textDocument/didOpen","params":{"textDocument":doc}}),
        json!({"id":2,"method":"textDocument/formatting","params":{"textDocument":{"uri": uri}}}),
        json!({"id":3,"method":"shutdown"}),
        json!({"method":"exit"}),
    ] {
        msg["jsonrpc"] = json!("2.0");
        let data = msg.to_string();
        write!(input, "Content-Length: {}\r\n\r\n{data}", data.len()).unwrap();
    }
    drop(input);
    let result = server.wait_with_output().unwrap();
    assert!(result.status.success());
    let mut frames = std::str::from_utf8(&result.stdout).unwrap();
    let mut msgs = vec![];
    while !frames.is_empty() {
        let (header, tail) = frames.split_once("\r\n\r\n").unwrap();
        let n = header
            .strip_prefix("Content-Length: ")
            .unwrap()
            .parse::<usize>()
            .unwrap();
        msgs.push(serde_json::from_str::<Value>(&tail[..n]).unwrap());
        frames = &tail[n..];
    }
    assert_eq!(msgs[1]["params"]["diagnostics"][0]["severity"], 3);
    assert_eq!(
        msgs[2]["result"][0]["newText"],
        "kind: ConfigMap\ndata:\n  {{- template \"demo.labels\" . }}\n  other: safe\n"
    );
}

#[test]
fn cache_invalidates_when_stdin_filepath_helpers_change() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    chart(root);
    let def = "{{- define \"demo.labels\" -}}\n  {{- if .Values.enabled }}\n  flag: true\n  {{- end }}\n{{- end -}}\n";
    fs::write(root.join("templates/_helpers.tpl"), def).unwrap();
    let src = "kind: ConfigMap\ndata:\n  {{- template \"demo.labels\" . }}\n  other: safe\n";
    let file = root.join("templates/demo.yaml");
    fs::write(&file, src).unwrap();
    let run = |verbose: bool| {
        let mut cmd = cli();
        cmd.current_dir(root)
            .env("CHARTFMT_CACHE_DIR", root.join(".cache"))
            .args(["--cache", "--check", "--stdin-filepath"])
            .arg(&file)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if verbose {
            cmd.arg("--verbose");
        }
        let mut child = cmd.spawn().unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(src.as_bytes())
            .unwrap();
        child.wait_with_output().unwrap()
    };
    let first = run(true);
    assert!(first.status.success(), "{:?}", first.stderr);
    assert!(!String::from_utf8_lossy(&first.stderr).contains("cache hit"));
    let second = run(true);
    assert!(second.status.success(), "{:?}", second.stderr);
    assert!(String::from_utf8_lossy(&second.stderr).contains("cache hit"));
    fs::write(
        root.join("templates/_helpers.tpl"),
        "{{- define \"demo.other\" -}}\n  {{- if .Values.enabled }}\n  flag: true\n  {{- end }}\n{{- end -}}\n",
    )
    .unwrap();
    let third = run(true);
    assert_eq!(third.status.code(), Some(2), "{:?}", third.stderr);
    assert!(!String::from_utf8_lossy(&third.stderr).contains("cache hit"));
}
