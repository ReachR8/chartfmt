use serde_json::Value;
use std::{fs, path::Path, process::Command};
use yaml_rust2::{Yaml, YamlLoader};

fn manifests(root: &Path, values: &str) -> Vec<Yaml> {
    let result = Command::new(std::env::var_os("HELM").unwrap_or_else(|| "helm".into()))
        .args(["template", "trial"])
        .arg(root)
        .args([
            "--api-versions",
            "policy/v1beta1/PodSecurityPolicy",
            "--set",
            values,
        ])
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let mut docs = YamlLoader::load_from_str(std::str::from_utf8(&result.stdout).unwrap()).unwrap();
    for doc in &mut docs {
        if let Some(name) = doc["metadata"]["name"].as_str()
            && let Some((prefix, suffix)) = name.rsplit_once('-')
            && prefix == "trial-podinfo-fault-test"
            && suffix.len() == 5
            && suffix.bytes().all(|c| c.is_ascii_alphanumeric())
        {
            doc["metadata"]["name"] = Yaml::String(prefix.into());
        }
    }
    docs
}

#[test]
#[ignore = "requires pinned bench cache and Helm"]
fn actual_templates() {
    let cache = Path::new("target/bench");
    let data: Vec<Value> =
        serde_json::from_str(&fs::read_to_string(cache.join("results.json")).unwrap()).unwrap();
    let charts: Vec<Value> = serde_json::from_str(include_str!("../bench/charts.json")).unwrap();
    assert_eq!(data.len(), 693);
    let mut full = 0;
    let mut count = 0;
    for row in &data {
        let chart = row["chart"].as_str().unwrap();
        let file = row["path"].as_str().unwrap();
        let entry = charts
            .iter()
            .find(|c| c["path"].as_str().unwrap().rsplit('/').next() == Some(chart))
            .unwrap();
        let base = cache
            .join(entry["id"].as_str().unwrap())
            .join(entry["path"].as_str().unwrap());
        let src = fs::read_to_string(base.join(file)).unwrap();
        if row["status"] == "excluded" {
            assert!(file.to_ascii_lowercase().ends_with(".md.gotmpl"));
            continue;
        }
        let mut helpers = chartfmt::ChartHelpers::default();
        let config = chartfmt::Config::default();
        if file.starts_with("templates/") && row["standalone_status"] != row["status"] {
            for entry in fs::read_dir(base.join("templates")).unwrap() {
                let path = entry.unwrap().path();
                if path.extension().is_some_and(|e| e == "tpl") {
                    helpers.add(&fs::read_to_string(path).unwrap());
                }
            }
        }
        let inspect = |src: &str| {
            if file == "values.yaml" {
                chartfmt::analyze_values(src, &config)
            } else if file.starts_with("templates/_") && file.ends_with(".tpl") {
                chartfmt::analyze_chart_helper(src, &config)
            } else {
                helpers.analyze(src, &config)
            }
        };
        let report = inspect(&src);
        let supported = report.issue.is_none() && !report.skipped;
        assert_eq!(
            supported,
            matches!(row["status"].as_str(), Some("clean" | "changed")),
            "{chart}/{file}"
        );
        full += usize::from(supported);
        if file == "values.yaml" && src != report.output {
            let tmp = tempfile::tempdir().unwrap();
            let root = tmp.path();
            fs::create_dir(root.join("templates")).unwrap();
            fs::write(
                root.join("Chart.yaml"),
                "apiVersion: v2\nname: probe\nversion: 1.0.0\n",
            )
            .unwrap();
            fs::write(root.join("templates/probe.yaml"),"apiVersion: v1\nkind: ConfigMap\nmetadata:\n  name: probe\ndata:\n  values: {{ .Values | toJson | sha256sum | quote }}\n").unwrap();
            fs::write(root.join("values.yaml"), &src).unwrap();
            let before = manifests(root, "probe=true");
            assert!(!before.is_empty());
            fs::write(root.join("values.yaml"), &report.output).unwrap();
            assert_eq!(before, manifests(root, "probe=true"), "{chart}");
        }
        let second = inspect(&report.output);
        assert_eq!(second.output, report.output, "{chart}/{file}");
        assert_eq!(second.skipped, report.skipped);
        if src == report.output || row["group"] != "template" {
            continue;
        }
        let (args, alt) = match chart {
            "prometheus-node-exporter" => (
                "serviceAccount.create=true,rbac.create=true",
                "serviceAccount.imagePullSecrets[0].name=registry,sidecars[0].name=probe,sidecars[0].image=probe:1",
            ),
            "external-secrets" => ("webhook.create=true", "webhook.annotations.owner=test"),
            "podinfo" => (
                "faults.testFail=true,faults.testTimeout=true",
                "image.pullPolicy=Always",
            ),
            "grafana" => (
                "testFramework.enabled=true,rbac.pspEnabled=true",
                "rbac.pspUseAppArmor=true",
            ),
            "cert-manager" => (
                "global.podSecurityPolicy.enabled=true",
                "global.podSecurityPolicy.useAppArmor=true",
            ),
            _ => panic!("add render values for {chart}/{file}"),
        };
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        fs::create_dir(root.join("templates")).unwrap();
        fs::write(
            root.join("Chart.yaml"),
            format!("apiVersion: v2\nname: {chart}\nversion: 1.0.0\nappVersion: 1.0.0\n"),
        )
        .unwrap();
        fs::copy(base.join("values.yaml"), root.join("values.yaml")).unwrap();
        for entry in fs::read_dir(base.join("templates")).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_some_and(|e| e == "tpl") {
                fs::copy(
                    &path,
                    root.join("templates").join(path.file_name().unwrap()),
                )
                .unwrap();
            }
        }
        let target = root.join("templates/source.yaml");
        for values in [args.to_owned(), format!("{args},{alt}")] {
            fs::write(&target, &src).unwrap();
            let before = manifests(root, &values);
            assert!(!before.is_empty(), "empty {chart}/{file}");
            fs::write(&target, &report.output).unwrap();
            assert_eq!(before, manifests(root, &values), "{chart}/{file}");
        }
        count += 1;
    }
    let original: Vec<_> = data
        .iter()
        .filter(|r| r["baseline"] == true && r["group"] == "template")
        .collect();
    assert_eq!(original.len(), 54);
    assert!(
        original
            .iter()
            .all(|r| matches!(r["status"].as_str(), Some("clean" | "changed")))
    );
    assert!(full >= 675, "only {full} fully checked");
    assert!(
        count >= 13,
        "expected at least thirteen changed templates, got {count}"
    );
}

#[test]
#[ignore = "requires pinned bench cache and Helm"]
fn upstream_helpers() {
    let cache = Path::new("target/bench");
    let charts: Vec<Value> = serde_json::from_str(include_str!("../bench/charts.json")).unwrap();
    let mut tested = 0;
    for c in charts {
        let base = cache
            .join(c["id"].as_str().unwrap())
            .join(c["path"].as_str().unwrap());
        let chart = base.file_name().unwrap().to_str().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir(root.join("templates")).unwrap();
        fs::write(
            root.join("Chart.yaml"),
            format!("apiVersion: v2\nname: {chart}\nversion: 1.0.0\nappVersion: 1.0.0\n"),
        )
        .unwrap();
        fs::copy(base.join("values.yaml"), root.join("values.yaml")).unwrap();
        let mut helpers = vec![];
        let mut fields = String::new();
        for entry in fs::read_dir(base.join("templates")).unwrap() {
            let path = entry.unwrap().path();
            if !path.extension().is_some_and(|e| e == "tpl") {
                continue;
            }
            let src = fs::read_to_string(&path).unwrap();
            let report = chartfmt::analyze(&src);
            let target = root.join("templates").join(path.file_name().unwrap());
            fs::write(&target, &src).unwrap();
            if report.issue.is_some() {
                continue;
            }
            let name = src
                .split("define \"")
                .nth(1)
                .unwrap()
                .split('"')
                .next()
                .unwrap();
            fields.push_str(&format!(
                "  helper{}: {{{{ include \"{name}\" . | b64enc | quote }}}}\n",
                helpers.len()
            ));
            helpers.push((target, src, report.output));
        }
        if helpers.is_empty() {
            continue;
        }
        fs::write(
            root.join("templates/probe.yaml"),
            format!("apiVersion: v1\nkind: ConfigMap\nmetadata:\n  name: probe\ndata:\n{fields}"),
        )
        .unwrap();
        for args in ["nameOverride=demo", "fullnameOverride=changed"] {
            for (path, src, _) in &helpers {
                fs::write(path, src).unwrap()
            }
            let before = manifests(root, args);
            for (path, _, out) in &helpers {
                fs::write(path, out).unwrap()
            }
            let after = manifests(root, args);
            assert_eq!(before, after, "{chart}");
        }
        tested += helpers.len();
    }
    assert!(tested >= 16);
}

#[test]
#[ignore = "requires pinned bench cache and Helm"]
fn alertmanager_conditional_affinity() {
    let base = Path::new("target/bench/charts/charts/alertmanager");
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    fs::create_dir(root.join("templates")).unwrap();
    for file in ["Chart.yaml", "values.yaml"] {
        fs::copy(base.join(file), root.join(file)).unwrap();
    }
    for entry in fs::read_dir(base.join("templates")).unwrap() {
        let path = entry.unwrap().path();
        if path.is_file() {
            fs::copy(
                &path,
                root.join("templates").join(path.file_name().unwrap()),
            )
            .unwrap();
        }
    }
    let file = root.join("templates/statefulset.yaml");
    let original = fs::read_to_string(&file).unwrap();
    assert_eq!(chartfmt::format(&original).unwrap(), original);
    let messy = original.replacen("weight: 100", "weight:    100", 1);
    assert_ne!(original, messy);
    assert_eq!(chartfmt::format(&messy).unwrap(), original);
    for values in [
        "podAntiAffinity=null,affinity=null",
        "podAntiAffinity=soft,configmapReload.enabled=true,configmapReload.extraArgs.probe[0]=one,configmapReload.extraArgs.probe[1]=two",
        "podAntiAffinity=hard,affinity.nodeAffinity.test=true",
    ] {
        fs::write(&file, &messy).unwrap();
        let before = manifests(root, values);
        assert!(
            before
                .iter()
                .any(|d| d["kind"].as_str() == Some("StatefulSet"))
        );
        fs::write(&file, &original).unwrap();
        assert_eq!(before, manifests(root, values));
    }
}
