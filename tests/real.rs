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
    check_templates(false);
}

#[test]
#[ignore = "requires extended bench cache and Helm"]
fn extended_templates() {
    check_templates(true);
}

fn index_helpers(path: &Path, helpers: &mut chartfmt::ChartHelpers) {
    for entry in fs::read_dir(path).unwrap() {
        let file = entry.unwrap().path();
        if file.is_dir() {
            index_helpers(&file, helpers);
        } else if file.extension().is_some_and(|e| e == "tpl") {
            helpers.add(&fs::read_to_string(file).unwrap());
        }
    }
}

fn check_templates(extended: bool) {
    let cache = Path::new("target/bench");
    let results = if extended {
        "extended-results.json"
    } else {
        "results.json"
    };
    let mut data: Vec<Value> =
        serde_json::from_str(&fs::read_to_string(cache.join(results)).unwrap()).unwrap();
    let mut charts: Vec<Value> =
        serde_json::from_str(include_str!("../bench/charts.json")).unwrap();
    if extended {
        assert_eq!(data.len(), 1274);
        data.retain(|r| r["extended"] == true);
        assert_eq!(data.len(), 581);
        let extra: std::collections::BTreeMap<String, Vec<String>> =
            serde_json::from_str(include_str!("../bench/extended.json")).unwrap();
        for (id, names) in extra {
            for name in names {
                charts.push(serde_json::json!({"id":id,"path":format!("charts/{name}")}));
            }
        }
    } else {
        assert_eq!(data.len(), 693);
    }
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
            index_helpers(&base.join("templates"), &mut helpers);
        }
        let inspect = |src: &str| {
            if file == "values.yaml" || file.starts_with("ci/") || file.starts_with("tests/") {
                chartfmt::analyze_values(src, &config)
            } else if file.starts_with("templates/")
                && file.rsplit('/').next().unwrap().starts_with('_')
                && file.ends_with(".tpl")
            {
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
            "tempo-distributed" | "prometheus-redis-exporter" => {
                ("rbac.create=true", "rbac.pspEnabled=true")
            }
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
    if extended {
        assert!(full >= 544, "only {full} checked in the additional charts");
        assert!(count >= 2);
        return;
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
    assert!(full >= 681, "only {full} fully checked");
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

fn local_helpers(base: &Path, root: &Path, helpers: &mut chartfmt::ChartHelpers) {
    fs::create_dir_all(root).unwrap();
    for entry in fs::read_dir(base).unwrap() {
        let path = entry.unwrap().path();
        let dst = root.join(path.file_name().unwrap());
        if path.is_dir() {
            local_helpers(&path, &dst, helpers);
        } else if path.extension().is_some_and(|e| e == "tpl") {
            let src = fs::read_to_string(&path).unwrap();
            helpers.add(&src);
            fs::write(dst, src).unwrap();
        }
    }
}

#[test]
#[ignore = "requires pinned bench cache and Helm"]
fn guarded_chart_context() {
    for (sub, file, values) in [
        (
            "charts/charts/kube-state-metrics",
            "servicemonitor.yaml",
            [
                "prometheus.monitor.enabled=true",
                "prometheus.monitor.enabled=true,prometheus.monitor.additionalLabels.team=ops,prometheus.monitor.sampleLimit=50,prometheus.monitor.targetLabels[0]=job",
            ],
        ),
        (
            "charts/charts/kube-state-metrics",
            "scrapeconfig.yaml",
            [
                "prometheus.scrapeconfig.enabled=true",
                "prometheus.scrapeconfig.enabled=true,prometheus.scrapeconfig.additionalLabels.team=ops,prometheus.scrapeconfig.targetLimit=10",
            ],
        ),
        (
            "extra2/deploy/charts/cert-manager",
            "deployment.yaml",
            ["replicaCount=1", "replicaCount=2,extraArgs[0]=--v=3"],
        ),
        (
            "extra4/deploy/charts/external-secrets",
            "deployment.yaml",
            ["createOperator=true", "createOperator=true,replicaCount=2"],
        ),
        (
            "grafana/charts/grafana",
            "dashboards-json-configmap.yaml",
            [
                "dashboards.default.first.json=example",
                "dashboards.default.first.file=dashboard.json",
            ],
        ),
    ] {
        let base = Path::new("target/bench").join(sub);
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let name = base.file_name().unwrap().to_str().unwrap();
        fs::write(
            root.join("Chart.yaml"),
            format!("apiVersion: v2\nname: {name}\nversion: 1.0.0\nappVersion: 1.0.0\n"),
        )
        .unwrap();
        fs::copy(base.join("values.yaml"), root.join("values.yaml")).unwrap();
        fs::write(root.join("dashboard.json"), "{\"title\":\"example\"}").unwrap();
        let mut helpers = chartfmt::ChartHelpers::default();
        local_helpers(
            &base.join("templates"),
            &root.join("templates"),
            &mut helpers,
        );
        let original = fs::read_to_string(base.join("templates").join(file)).unwrap();
        let messy = original.replacen("kind: ", "kind:    ", 1);
        assert_ne!(original, messy);
        let report = helpers.analyze(&messy, &Default::default());
        if file == "dashboards-json-configmap.yaml" {
            assert_eq!(
                report.issue.unwrap().reason,
                "overlapping block scalar sources"
            );
            assert!(!report.skipped);
        } else {
            assert!(report.issue.is_none(), "{sub}/{file} {:?}", report.issue);
        }
        assert_eq!(report.output, original, "{sub}/{file}");
        let path = root.join("templates").join(file);
        for v in values {
            fs::write(&path, &messy).unwrap();
            let before = manifests(root, v);
            assert!(!before.is_empty(), "{file} {v}");
            fs::write(&path, &report.output).unwrap();
            assert_eq!(before, manifests(root, v), "{file} {v}");
        }
    }
}

#[test]
#[ignore = "requires extended bench cache and Helm"]
fn delegated_document() {
    let base = Path::new("target/bench/grafana/charts/tempo-distributed");
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let mut helpers = chartfmt::ChartHelpers::default();
    fs::copy(base.join("values.yaml"), root.join("values.yaml")).unwrap();
    fs::write(
        root.join("Chart.yaml"),
        "apiVersion: v2\nname: tempo-distributed\nversion: 1.0.0\nappVersion: 1.0.0\n",
    )
    .unwrap();
    local_helpers(
        &base.join("templates"),
        &root.join("templates"),
        &mut helpers,
    );
    let source =
        fs::read_to_string(base.join("templates/distributor/servicemonitor-distributor.yaml"))
            .unwrap();
    let path = root.join("templates/source.yaml");
    let report = helpers.analyze(&source, &Default::default());
    assert!(report.issue.is_none(), "{:?}", report.issue);
    assert_eq!(report.output, source);
    for values in [
        "metaMonitoring.serviceMonitor.enabled=false",
        "metaMonitoring.serviceMonitor.enabled=true",
        "metaMonitoring.serviceMonitor.enabled=true,metaMonitoring.serviceMonitor.labels.team=infra",
    ] {
        fs::write(&path, &source).unwrap();
        let baseline = manifests(root, values);
        if values.ends_with("false") {
            assert!(baseline.is_empty());
        } else {
            assert_eq!(baseline[0]["kind"].as_str(), Some("ServiceMonitor"));
        }
        fs::write(&path, &report.output).unwrap();
        assert_eq!(baseline, manifests(root, values));
    }
}
