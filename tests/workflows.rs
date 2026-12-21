use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Stdio},
    thread,
    time::Duration,
};

fn cli(dir: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_chartfmt"));
    command
        .current_dir(dir)
        .env("CHARTFMT_CACHE_DIR", dir.join(".cache"));
    command
}
fn run(dir: &Path, args: &[&str], code: i32) -> String {
    let result = cli(dir).args(args).output().unwrap();
    assert_eq!(
        result.status.code(),
        Some(code),
        "{args:?} {}",
        String::from_utf8_lossy(&result.stderr)
    );
    String::from_utf8(result.stdout).unwrap()
}
fn sample(root: &Path, name: &str) {
    let dir = root.join(name);
    fs::create_dir_all(dir.join("templates")).unwrap();
    fs::write(
        dir.join("Chart.yaml"),
        "apiVersion: v2\nname: demo\nversion: 1.0.0\n",
    )
    .unwrap();
    fs::write(dir.join("templates/a.yaml"), "kind:   Pod\n").unwrap();
    fs::write(dir.join("templates/b.yml"), "kind: Service\n").unwrap();
    fs::write(dir.join("templates/README.md.gotmpl"), "not:   YAML!\n").unwrap();
}

#[test]
fn setup_is_create_only_and_reports_invalid_config() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    run(root, &["--init"], 0);
    let path = root.join(".chartfmt.toml");
    let initial = fs::read(&path).unwrap();
    run(root, &["--init"], 2);
    assert_eq!(initial, fs::read(&path).unwrap());
    let info = run(root, &["--doctor"], 0);
    assert!(
        info.contains(env!("CARGO_PKG_VERSION"))
            && info.contains(".chartfmt.toml")
            && info.contains("optional")
    );
    fs::write(path, "indent_size = 0").unwrap();
    run(root, &["--doctor"], 2);
}
#[test]
fn discovery_parallelism_and_cache_are_transparent() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    run(root, &["--recursive", "--check"], 2);
    let empty = run(root, &["--recursive", "--sarif"], 2);
    let report: Value = serde_json::from_str(&empty).unwrap();
    assert_eq!(report["runs"][0]["results"][0]["ruleId"], "chartfmt/failed");
    for name in [
        "a",
        "b/nested",
        "a/charts/child",
        ".git/hidden",
        "node_modules/demo",
        "target/demo",
    ] {
        sample(root, name);
    }
    let serial = run(root, &["--recursive", "--json", "--jobs", "1"], 1);
    let parallel = run(
        root,
        &["--json", "--recursive", "--jobs", "4", "--cache"],
        1,
    );
    assert_eq!(serial, parallel);
    let data: Value = serde_json::from_str(&serial).unwrap();
    assert_eq!(data["summary"]["excluded"], 3);
    assert_eq!(data["summary"]["changed"], 3);
    assert_eq!(data["summary"]["clean"], 3);
    let cached = cli(root)
        .args(["--check", "--recursive", "--cache", "--verbose"])
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8_lossy(&cached.stderr)
            .matches("cache hit")
            .count(),
        3
    );
    assert!(
        !fs::read(root.join(".cache/clean-v1"))
            .unwrap()
            .windows(4)
            .any(|w| w == b"kind")
    );
    run(root, &["--write", "--recursive", "--jobs", "2"], 0);
    run(root, &["--check", "--recursive", "--cache"], 0);
    assert_eq!(
        fs::read_to_string(root.join("a/templates/README.md.gotmpl")).unwrap(),
        "not:   YAML!\n"
    );
    fs::write(root.join("a/templates/a.yaml"), "k:   changed\n").unwrap();
    run(root, &["--check", "--recursive", "--cache"], 1);
    run(root, &["--check", "--jobs", "0", "a"], 2);
    run(root, &["--check", "--jobs", "65", "a"], 2);
    run(root, &["--watch", "--json", "a"], 2);
    run(root, &["--watch", "-"], 2);
}
#[test]
fn cache_invalidates_on_settings_helper_and_file_kind() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    sample(root, ".");
    let file = root.join("templates/a.yaml");
    let helper = root.join("templates/_helpers.tpl");
    fs::write(&file, "root:\n  child: true\n").unwrap();
    run(root, &["--cache", "--check", "."], 0);
    fs::write(root.join(".chartfmt.toml"), "indent_size = 4\n").unwrap();
    run(root, &["--cache", "--check", "."], 1);
    fs::write(&file, "{{- include \"validate\" . }}\nkind: Pod\n").unwrap();
    fs::write(&helper,"{{- define \"validate\" -}}\n{{- if .bad }}{{- fail \"invalid\" }}{{- end }}\n{{- end }}\n").unwrap();
    run(root, &["--cache", "--check", "--yaml-only", "."], 0);
    fs::write(&helper, "{{- define \"validate\" -}}nonempty{{- end }}").unwrap();
    run(root, &["--cache", "--check", "--yaml-only", "."], 2);
    let text = "name: '{{ else }}'\n";
    fs::write(root.join("values.yaml"), text).unwrap();
    fs::write(&file, text).unwrap();
    run(root, &["--cache", "--check", "values.yaml"], 0);
    run(root, &["--cache", "--check", "templates/a.yaml"], 2);
}
#[test]
fn colored_diff_and_ci_reports() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let file = "a, b%25.yaml";
    fs::write(root.join(file), "# example\nkind:    Pod\n").unwrap();
    let colored = run(root, &["--diff", "--color", "always", file], 0);
    assert!(colored.contains("\x1b[32m+kind: Pod"));
    let plain = run(root, &["--diff", "--color", "never", file], 0);
    assert!(!plain.contains('\x1b'));
    let annotations = run(root, &["--github", file], 1);
    assert!(annotations.contains("::error file=a%2C b%2525.yaml,line=2,title=chartfmt::"));
    fs::write(root.join("bad.yaml"), "{{ if .broken }}\n").unwrap();
    let report = run(root, &["--sarif", file, "bad.yaml"], 2);
    let log: Value = serde_json::from_str(&report).unwrap();
    assert_eq!(log["version"], "2.1.0");
    let results = &log["runs"][0]["results"];
    assert_eq!(results[0]["ruleId"], "chartfmt/changed");
    let loc = &results[0]["locations"][0]["physicalLocation"];
    assert_eq!(loc["region"]["startLine"], 2);
    assert!(
        loc["artifactLocation"]["uri"]
            .as_str()
            .unwrap()
            .contains("%20")
    );
    assert_eq!(results[1]["ruleId"], "chartfmt/skipped");
    run(root, &["--json", "--sarif", file], 2);
    run(root, &["--github", "--write", file], 2);
    run(root, &["--color", "maybe", file], 2);
}
#[test]
fn watch_keeps_other_files_active_during_a_rename() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let a = root.join("a.yaml");
    let b = root.join("b.yaml");
    fs::write(&a, "kind:   Pod\n").unwrap();
    fs::write(&b, "kind: Service\n").unwrap();
    let mut child = cli(root)
        .args(["--watch", "--write", "a.yaml", "b.yaml"])
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let wait = |path: &Path, want: &str| {
        (0..100).any(|_| {
            thread::sleep(Duration::from_millis(50));
            fs::read_to_string(path).ok().as_deref() == Some(want)
        })
    };
    let started = wait(&a, "kind: Pod\n");
    fs::rename(&a, root.join("old.yaml")).unwrap();
    fs::write(&b, "kind:    Secret\n").unwrap();
    let other = wait(&b, "kind: Secret\n");
    fs::write(&a, "kind:    Job\n").unwrap();
    let restored = wait(&a, "kind: Job\n");
    let _ = child.kill();
    child.wait().unwrap();
    assert!(
        started && other && restored,
        "started={started}, other={other}, restored={restored}"
    );
}

#[test]
fn watch_reloads_config_and_formats_new_files() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    sample(root, ".");
    let mut child = cli(root)
        .args(["--watch", "--write", "."])
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let wait = |name: &str, want: &str| {
        (0..150).any(|_| {
            thread::sleep(Duration::from_millis(50));
            fs::read_to_string(root.join(name)).ok().as_deref() == Some(want)
        })
    };
    let initial = wait("templates/a.yaml", "kind: Pod\n");
    fs::write(root.join(".chartfmt.toml"), "indent_size = 4\n").unwrap();
    fs::write(root.join("templates/c.yaml"), "spec:\n  key:    value\n").unwrap();
    let next = wait("templates/c.yaml", "spec:\n    key: value\n");
    let _ = child.kill();
    child.wait().unwrap();
    assert!(initial && next);
}

#[test]
fn lsp_formats_only_verified_in_memory_documents() {
    let temp = tempfile::tempdir().unwrap();
    let mut server = cli(temp.path())
        .args(["--lsp", "--stdio"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = server.stdin.take().unwrap();
    let doc = json!({"uri":"untitled:demo","languageId":"helm","version":1,"text":"# test\r\nkind:   '🦀'"});
    let doc2 = json!({"uri":"untitled:demo","version":2});
    for mut msg in [
        json!({"id":1,"method":"initialize"}),
        json!({"method":"textDocument/didOpen","params":{"textDocument":doc}}),
        json!({"method":"workspace/didChangeWatchedFiles","params":{"changes":[{"uri":"file:///project/.chartfmt.toml","type":2}]}}),
        json!({"id":2,"method":"textDocument/formatting","params":{"textDocument":doc}}),
        json!({"method":"textDocument/didChange","params":{"textDocument":doc2,"contentChanges":[{"text":"kind:   Pod\n{{- if .missing }}\n"}]}}),
        json!({"id":3,"method":"textDocument/formatting","params":{"textDocument":doc2}}),
        json!({"method":"textDocument/didClose","params":{"textDocument":doc2}}),
        json!({"id":4,"method":"other"}),
        json!({"id":5,"method":"shutdown"}),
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
    assert_eq!(msgs[0]["result"]["capabilities"]["textDocumentSync"], 1);
    assert_eq!(
        msgs[1]["params"]["diagnostics"][0]["range"]["start"]["line"],
        1
    );
    assert_eq!(msgs.remove(2), msgs[1]);
    assert_eq!(msgs[2]["result"][0]["newText"], "# test\r\nkind: '🦀'");
    assert_eq!(msgs[2]["result"][0]["range"]["end"]["character"], 12);
    assert_eq!(msgs[3]["params"]["diagnostics"][0]["severity"], 2);
    assert_eq!(msgs[4]["result"], json!([]));
    assert_eq!(msgs[5]["params"]["diagnostics"], json!([]));
    assert_eq!(msgs[6]["error"]["code"], -32601);
    assert_eq!(msgs[7]["result"], Value::Null);
}

#[test]
fn checking_another_file_preserves_clean_cache_entries() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    for name in ["a.yaml", "b.yaml"] {
        fs::write(root.join(name), format!("name: {name}\n")).unwrap();
        run(root, &["--cache", "--check", name], 0);
    }
    let result = cli(root)
        .args(["--cache", "--check", "--verbose", "a.yaml"])
        .output()
        .unwrap();
    assert!(result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("cache hit"));
}
