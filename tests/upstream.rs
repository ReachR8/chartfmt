//! Whole-chart checks, independent of the original 693-file benchmark.
use std::{fs, path::Path, process::Command};
use yaml_rust2::{Yaml, YamlLoader};

fn copy_tree(src: &Path, dst: &Path) {
    fs::create_dir_all(dst).unwrap();
    for entry in fs::read_dir(src).unwrap() {
        let e = entry.unwrap();
        let target = dst.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            copy_tree(&e.path(), &target);
        } else {
            assert!(e.file_type().unwrap().is_file());
            fs::copy(e.path(), target).unwrap();
        }
    }
}

fn fixture(path: &str) -> tempfile::TempDir {
    let src = Path::new(path);
    let tmp = tempfile::tempdir().unwrap();
    for name in ["Chart.yaml", "values.yaml"] {
        fs::copy(src.join(name), tmp.path().join(name)).unwrap();
    }
    copy_tree(&src.join("templates"), &tmp.path().join("templates"));
    tmp
}

fn report(root: &Path) -> serde_json::Value {
    let result = Command::new(env!("CARGO_BIN_EXE_chartfmt"))
        .arg("--json")
        .arg(root)
        .output()
        .unwrap();
    let json: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(
        json["exit_code"].as_i64(),
        result.status.code().map(i64::from)
    );
    assert_eq!(json["summary"]["failed"], 0);
    assert_eq!(json["summary"]["skipped"], 0);
    json
}

fn apply(root: &Path, code: i32) {
    let run = Command::new(env!("CARGO_BIN_EXE_chartfmt"))
        .arg("--write")
        .arg(root)
        .output()
        .unwrap();
    assert_eq!(
        run.status.code(),
        Some(code),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    let r = report(root);
    for file in r["files"].as_array().unwrap() {
        assert_eq!(file["changed"], false, "second pass: {file}");
    }
}

fn render(root: &Path, values: &str) -> Vec<Yaml> {
    let mut cmd = Command::new(std::env::var_os("HELM").unwrap_or_else(|| "helm".into()));
    cmd.args(["template", "trial"]).arg(root);
    if !values.is_empty() {
        cmd.args(["--set", values]);
    }
    let output = cmd.output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    YamlLoader::load_from_str(std::str::from_utf8(&output.stdout).unwrap()).unwrap()
}

// Only ignore fields that actually differ in two control renders and belong
// to a known generated field. Never print rendered secrets on failure.
fn compare(a: &[Yaml], b: &[Yaml], post: &[Yaml]) {
    assert_eq!(a.len(), b.len());
    assert_eq!(a.len(), post.len());
    let mut pvcs = 0;
    for ((first, second), after) in a.iter().zip(b).zip(post) {
        let kind = first["kind"].as_str().unwrap();
        let name = first["metadata"]["name"].as_str().unwrap();
        if kind == "PersistentVolumeClaim" {
            pvcs += 1;
        }
        let mut normalized = after.clone();
        let mut control = second.clone();
        let keys: &[&str] = match kind {
            "Secret" => &[
                "secret",
                "tls.key",
                "tls.crt",
                "ca.crt",
                "CSRF_KEY",
                "JOBSERVICE_SECRET",
                "REGISTRY_HTTP_SECRET",
                "REGISTRY_HTPASSWD",
            ],
            "Deployment" => &[
                "checksum/secret",
                "checksum/secret-core",
                "checksum/secret-jobservice",
            ],
            _ => &[],
        };
        for key in keys {
            let at = |doc: &Yaml| {
                if kind == "Secret" {
                    doc["data"][*key].clone()
                } else {
                    doc["spec"]["template"]["metadata"]["annotations"][*key].clone()
                }
            };
            let old = at(first);
            if old == at(second) {
                continue;
            }
            for doc in [&mut normalized, &mut control] {
                let new = at(doc);
                assert!(
                    old.as_str().is_some_and(|s| !s.is_empty())
                        && new.as_str().is_some_and(|s| !s.is_empty())
                        && old != new,
                    "{kind} {name} {key}"
                );
                if kind == "Secret" {
                    doc["data"][*key] = old.clone();
                } else {
                    doc["spec"]["template"]["metadata"]["annotations"][*key] = old.clone();
                }
            }
        }
        assert!(
            first == &control,
            "unexpected random field in {kind}/{name}"
        );
        assert!(first == &normalized, "render changed in {kind}/{name}");
    }
    assert_eq!(pvcs, 2);
}

#[test]
#[ignore = "requires pinned Harbor checkout and Helm"]
fn harbor() {
    let tmp = fixture("target/harbor");
    let root = tmp.path();
    let r = report(root);
    assert_eq!(r["summary"]["discovered"], 56);
    assert_eq!(r["summary"]["processed"], 53);
    assert_eq!(r["summary"]["partial"], 3);
    assert_eq!(r["summary"]["changed"], 2);
    for file in r["files"].as_array().unwrap() {
        let name = file["path"].as_str().unwrap().replace('\\', "/");
        if file["status"] == "partial" {
            assert!(
                name.ends_with("/_helpers.tpl")
                    || name.ends_with("/nginx/service.yaml")
                    || name.ends_with("/redis/service.yaml"),
                "{name}"
            );
        }
    }
    let mut populated = String::from(
        "trace.enabled=true,metrics.enabled=true,metrics.serviceMonitor.enabled=true,metrics.serviceMonitor.metricRelabelings[0].action=keep,expose.type=clusterIP,expose.tls.auto.commonName=192.0.2.1",
    );
    for component in [
        "portal",
        "jobservice",
        "registry",
        "core",
        "exporter",
        "trivy",
        "nginx",
    ] {
        for i in 0..2 {
            populated.push_str(&format!(
                ",{component}.topologySpreadConstraints[{i}].maxSkew=1"
            ));
        }
    }
    let variants = [
        "",
        populated.as_str(),
        "trace.enabled=true,trace.provider=otel,expose.type=nodePort,expose.tls.auto.commonName=harbor.test",
    ];
    let baseline = variants.map(|v| (render(root, v), render(root, v)));
    assert_eq!(baseline[0].0.len(), 31);
    assert!(
        baseline[1]
            .0
            .iter()
            .any(|d| d["kind"].as_str() == Some("ServiceMonitor"))
    );
    assert!(
        baseline[1]
            .0
            .iter()
            .filter(
                |d| d["spec"]["template"]["spec"]["topologySpreadConstraints"]
                    .as_vec()
                    .is_some_and(|a| a.len() == 2)
            )
            .count()
            >= 7
    );
    // Exercise the structural fallback on a real edit in a large Deployment.
    // The injected whitespace must be the only extra diff.
    let deployment = root.join("templates/portal/deployment.yaml");
    let original = fs::read_to_string(&deployment).unwrap();
    let messy = original.replacen("component: portal", "component:    portal", 1);
    assert_ne!(messy, original);
    fs::write(&deployment, messy).unwrap();
    let helper = root.join("templates/_helpers.tpl");
    let untouched = fs::read(&helper).unwrap();
    let run = Command::new(env!("CARGO_BIN_EXE_chartfmt"))
        .args(["--write", "--yaml-only"])
        .arg(root)
        .output()
        .unwrap();
    assert_eq!(run.status.code(), Some(2));
    assert_eq!(fs::read_to_string(&deployment).unwrap(), original);
    assert_eq!(fs::read(&helper).unwrap(), untouched);
    assert_eq!(report(root)["summary"]["changed"], 0);
    for ((a, b), v) in baseline.iter().zip(variants) {
        compare(a, b, &render(root, v));
    }
    apply(root, 2);
    for ((a, b), v) in baseline.iter().zip(variants) {
        compare(a, b, &render(root, v));
    }
}

#[test]
#[ignore = "requires pinned KEDA checkout and Helm"]
fn keda() {
    let tmp = fixture("target/keda/external-scaler-azure-cosmos-db");
    let root = tmp.path();
    let values = ["", "additionalLabels.team=infra"];
    let before = values.map(|v| render(root, v));
    assert!(!before[0].is_empty() && before[0] != before[1]);
    assert_eq!(report(root)["summary"]["changed"], 1);
    apply(root, 0);
    for (a, v) in before.iter().zip(values) {
        assert!(a == &render(root, v));
    }
}
