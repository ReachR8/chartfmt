use serde_json::Value;
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};

fn run(root: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_chartfmt"))
        .current_dir(root)
        .args(args)
        .output()
        .unwrap()
}

fn git(root: &Path, args: &[&str]) {
    let result = Command::new("git")
        .current_dir(root)
        .args([
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=test@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "-c",
            "core.autocrlf=false",
        ])
        .args(args)
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
}

fn report(root: &Path, args: &[&str], code: i32) -> Value {
    let output = run(root, args);
    assert_eq!(
        output.status.code(),
        Some(code),
        "{} {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn yaml_only_and_excludes() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    fs::create_dir_all(root.join("templates/gen/sub")).unwrap();
    let src = "kind:    Pod\r\n";
    for file in [
        "good.yaml",
        "good.yml",
        "skip.yaml",
        "gen/sub/skip.yml",
        "_helpers.tpl",
        "notes.gotmpl",
    ] {
        fs::write(root.join("templates").join(file), src).unwrap();
    }
    let config = root.join(".chartfmt.toml");
    fs::write(&config, "exclude = ['templates/gen/**','templates/skip.*']").unwrap();
    let r = report(root, &["--json", "--yaml-only", "."], 1);
    assert_eq!(r["summary"]["discovered"], 4);
    assert_eq!(r["summary"]["excluded"], 2);
    assert_eq!(r["summary"]["changed"], 2);
    assert_eq!(r["summary"]["skipped"], 0);
    assert_eq!(
        run(root, &["--write", "--yaml-only", "templates/_helpers.tpl"])
            .status
            .code(),
        Some(2)
    );
    assert_eq!(run(root, &["--yaml-only", "-"]).status.code(), Some(2));
    assert!(run(root, &["--yaml-only", "--write", "."]).status.success());
    for file in [
        "skip.yaml",
        "gen/sub/skip.yml",
        "_helpers.tpl",
        "notes.gotmpl",
    ] {
        assert_eq!(
            fs::read_to_string(root.join("templates").join(file)).unwrap(),
            src
        );
    }
    for file in ["good.yaml", "good.yml"] {
        assert_eq!(
            fs::read_to_string(root.join("templates").join(file)).unwrap(),
            "kind: Pod\r\n"
        );
    }
    fs::write(
        root.join("override.json"),
        r#"{"exclude":["templates/*.yaml"]}"#,
    )
    .unwrap();
    let r = report(
        root,
        &["--json", "--config", "override.json", "templates/skip.yaml"],
        0,
    );
    assert_eq!(r["files"][0]["status"], "excluded");
    for bad in ["['[']", "'bad'", "[2]", "['../other']"] {
        fs::write(&config, format!("exclude = {bad}")).unwrap();
        assert_eq!(run(root, &["--write", "."]).status.code(), Some(2));
        assert_eq!(
            fs::read_to_string(root.join("templates/skip.yaml")).unwrap(),
            src
        );
    }
}

#[test]
fn changed_files_are_relative_to_each_chart() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let chart = root.join("test chart");
    let templates = chart.join("templates");
    fs::create_dir_all(&templates).unwrap();
    let src = "kind:   Pod\n";
    for file in [
        "base.yaml",
        "stage.yaml",
        "work.yml",
        "old.yaml",
        "delete.yaml",
        "branch.yaml",
    ] {
        fs::write(templates.join(file), src).unwrap();
    }
    assert_eq!(
        run(&chart, &["--changed", "--check", "."]).status.code(),
        Some(2)
    );
    git(root, &["init", "-q"]);
    git(root, &["add", "."]);
    git(root, &["commit", "-qm", "base"]);
    git(root, &["branch", "baseline"]);
    assert_eq!(
        report(&chart, &["--changed", "--json", "."], 0)["summary"]["discovered"],
        0
    );
    fs::write(templates.join("branch.yaml"), "kind:    Service\n").unwrap();
    git(root, &["commit", "-qam", "branch"]);
    fs::write(templates.join("stage.yaml"), "kind:    Secret\n").unwrap();
    git(&templates, &["add", "stage.yaml"]);
    git(&templates, &["mv", "old.yaml", "new name.yaml"]);
    fs::remove_file(templates.join("delete.yaml")).unwrap();
    fs::write(templates.join("work.yml"), "kind:    Test\n").unwrap();
    fs::write(templates.join("-test [1].yaml"), src).unwrap();
    fs::write(templates.join("misc.tpl"), src).unwrap();
    for dir in ["test chart", "./test chart"] {
        let r = report(root, &["--changed", "--yaml-only", "--json", dir], 1);
        assert_eq!(r["summary"]["changed"], 4, "{r}");
    }
    assert_eq!(
        report(&templates, &["--changed", "--json", "work.yml"], 1)["summary"]["changed"],
        1
    );
    let r = report(
        &chart,
        &["--changed-since", "baseline", "--json", ".", "."],
        1,
    );
    assert_eq!(r["summary"]["changed"], 6, "{r}");
    assert_eq!(
        run(
            root,
            &["--changed-since", "nonexistent", "--write", "test chart"]
        )
        .status
        .code(),
        Some(2)
    );
    assert_eq!(
        run(root, &["--changed", "--changed-since", "baseline", "."])
            .status
            .code(),
        Some(2)
    );
    assert!(
        run(&chart, &["--changed", "--yaml-only", "--write", "."])
            .status
            .success()
    );
    for file in ["base.yaml", "misc.tpl"] {
        assert_eq!(fs::read_to_string(templates.join(file)).unwrap(), src);
    }
    assert_eq!(
        fs::read_to_string(templates.join("branch.yaml")).unwrap(),
        "kind:    Service\n"
    );
    for file in ["stage.yaml", "work.yml", "new name.yaml", "-test [1].yaml"] {
        assert!(
            !fs::read_to_string(templates.join(file))
                .unwrap()
                .contains("  ")
        );
    }
}
