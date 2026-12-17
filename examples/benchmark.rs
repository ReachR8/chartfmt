use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    env, fs,
    path::{Path, PathBuf},
    process::Command,
    time::Instant,
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn git(dir: &Path, args: &[&str]) -> Result<String> {
    let result = Command::new("git").current_dir(dir).args(args).output()?;
    if !result.status.success() {
        return Err(format!(
            "git {args:?} in {}: {}",
            dir.display(),
            String::from_utf8_lossy(&result.stderr)
        )
        .into());
    }
    Ok(String::from_utf8(result.stdout)?.trim().to_owned())
}
fn collect(dir: &Path, files: &mut Vec<PathBuf>) -> Result<()> {
    for item in fs::read_dir(dir)? {
        let item = item?;
        let path = item.path();
        let kind = item.file_type()?;
        if kind.is_symlink() {
            return Err(format!("unexpected symlink {}", path.display()).into());
        }
        if kind.is_dir() {
            collect(&path, files)?
        } else if kind.is_file()
            && matches!(
                path.extension().and_then(|x| x.to_str()),
                Some("yaml" | "yml" | "tpl" | "gotmpl")
            )
        {
            files.push(path)
        }
    }
    Ok(())
}
fn main() -> Result<()> {
    let mut cache = PathBuf::from("target/bench");
    let mut extended = false;
    let mut offline = false;
    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--extended" => extended = true,
            "--offline" => offline = true,
            "--cache" => cache = PathBuf::from(args.next().ok_or("missing cache path")?),
            _ => return Err(format!("unknown argument {arg}").into()),
        }
    }
    let exe = env::current_exe()?
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join(format!("chartfmt{}", env::consts::EXE_SUFFIX));
    if !exe.is_file() {
        return Err("build chartfmt in the same profile first".into());
    }
    let mut charts: Vec<Value> = serde_json::from_str(include_str!("../bench/charts.json"))?;
    if extended {
        let extras: BTreeMap<String, Vec<String>> =
            serde_json::from_str(include_str!("../bench/extended.json"))?;
        for (id, names) in extras {
            let source = charts
                .iter()
                .find(|c| c["id"] == id)
                .ok_or("missing extended chart repository")?
                .clone();
            for name in names {
                charts.push(json!({"id":id,"repo":source["repo"],"sha":source["sha"],"path":format!("charts/{name}"),"added":true,"extended":true}));
            }
        }
    }
    println!("{} pinned charts", charts.len());
    let mut rows = Vec::new();
    let defaults = tempfile::NamedTempFile::new()?;
    fs::write(defaults.path(), "{}")?;
    for chart in charts {
        let get = |key: &str| chart[key].as_str().expect("invalid chart manifest");
        let dir = cache.join(get("id"));
        let sub = get("path");
        let root = dir.join(sub);
        let sha = get("sha");
        if !dir.try_exists()? && !offline {
            fs::create_dir_all(&dir)?;
            git(&dir, &["init", "--quiet"])?;
            git(
                &dir,
                &[
                    "remote",
                    "add",
                    "origin",
                    &format!("https://github.com/{}.git", get("repo")),
                ],
            )?;
            git(
                &dir,
                &["fetch", "--depth=1", "--filter=blob:none", "origin", sha],
            )?;
            git(&dir, &["sparse-checkout", "set", sub])?;
            git(&dir, &["checkout", "--quiet", "--detach", "FETCH_HEAD"])?;
        }
        if git(&dir, &["rev-parse", "HEAD"])? != sha {
            return Err(format!("wrong revision in {}", dir.display()).into());
        }
        if !offline && !root.try_exists()? {
            git(&dir, &["sparse-checkout", "add", sub])?;
        }
        if !root.join("Chart.yaml").is_file()
            || !git(&dir, &["status", "--porcelain", "--", sub])?.is_empty()
        {
            return Err(format!("missing or modified chart {}", root.display()).into());
        }
        let root = root.canonicalize()?;
        let mut files = Vec::new();
        collect(&root, &mut files)?;
        files.sort();
        // Collect directory results separately. Unlike individual paths this
        // invocation sees local helper definitions and underscore helper files.
        let mut chart_rows = BTreeMap::new();
        if root.join("templates").is_dir() {
            let run = Command::new(&exe)
                .args(["--check", "--json", "--config"])
                .arg(defaults.path())
                .arg("--")
                .arg(&root)
                .output()?;
            let data: Value = serde_json::from_slice(&run.stdout)?;
            if data["summary"]["failed"] != 0
                || run.status.code().map(i64::from) != data["exit_code"].as_i64()
            {
                return Err("invalid chart result".into());
            }
            for item in data["files"].as_array().ok_or("missing chart results")? {
                chart_rows.insert(
                    PathBuf::from(item["path"].as_str().ok_or("missing chart path")?),
                    item.clone(),
                );
            }
        }
        for batch in files.chunks(50) {
            let timer = Instant::now();
            let run = Command::new(&exe)
                .args(["--check", "--json", "--config"])
                .arg(defaults.path())
                .arg("--")
                .args(batch)
                .output()?;
            let data: Value = serde_json::from_slice(&run.stdout)
                .map_err(|e| format!("{e}: {}", String::from_utf8_lossy(&run.stderr)))?;
            let ms = timer.elapsed().as_secs_f64() * 1000. / batch.len() as f64;
            let items = data["files"].as_array().ok_or("missing CLI results")?;
            if items.len() != batch.len()
                || data["summary"]["failed"] != 0
                || run.status.code().map(i64::from) != data["exit_code"].as_i64()
            {
                return Err("incomplete benchmark".into());
            }
            for file in batch {
                let item = items
                    .iter()
                    .find(|item| item["path"].as_str().is_some_and(|p| Path::new(p) == file))
                    .ok_or("missing file result")?;
                let path = file
                    .strip_prefix(&root)?
                    .to_str()
                    .ok_or("non UTF-8 filename")?
                    .replace('\\', "/");
                let group = if path.ends_with(".tpl") || path.ends_with(".gotmpl") {
                    "helper"
                } else if path.starts_with("templates/") {
                    "template"
                } else {
                    "yaml"
                };
                let standalone = &item["status"];
                let item = chart_rows.get(file).unwrap_or(item);
                rows.push(json!({"standalone_status":standalone,"chart":sub.rsplit('/').next(),"path":path,"group":group,"status":item["status"],"changed":item["changed"],"reason":item["reason"],"line":item["line"],"extended":chart["extended"]==true,"added":chart["added"]==true,"baseline":chart["baseline"]==true && path.ends_with(".yaml"),"ms":ms}));
            }
        }
    }
    for set in ["baseline", "original8", "original12", "all"] {
        let subset: Vec<_> = rows
            .iter()
            .filter(|r| match set {
                "baseline" => r["baseline"] == true,
                "original8" => r["added"] == false,
                "original12" => r["extended"] == false,
                _ => true,
            })
            .collect();
        for group in ["template", "yaml", "helper", "total"] {
            let mut counts = [0usize; 4];
            for r in subset
                .iter()
                .filter(|r| group == "total" || r["group"] == group)
            {
                counts[match r["status"].as_str() {
                    Some("clean" | "changed") => 0,
                    Some("partial") => 1,
                    Some("skipped") => 2,
                    Some("excluded") => 3,
                    _ => return Err("unexpected status".into()),
                }] += 1;
            }
            let [full, partial, skipped, excluded] = counts;
            println!(
                "{set} {group} full={full} partial={partial} skipped={skipped} excluded={excluded} total={}",
                full + partial + skipped + excluded
            );
        }
        let standalone = subset
            .iter()
            .filter(|r| matches!(r["standalone_status"].as_str(), Some("clean" | "changed")))
            .count();
        println!("{set} standalone full={standalone}");
        println!(
            "{set} CLI time (ms) {:.0}",
            subset
                .iter()
                .map(|r| r["ms"].as_f64().unwrap())
                .sum::<f64>()
        );
    }
    let mut reasons = BTreeMap::new();
    for reason in rows.iter().filter_map(|r| r["reason"].as_str()) {
        *reasons.entry(reason).or_insert(0usize) += 1;
    }
    let mut ranked: Vec<_> = reasons.into_iter().collect();
    ranked.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
    for (reason, n) in ranked.into_iter().take(10) {
        println!("{n} {reason}")
    }
    fs::write(
        cache.join(if extended {
            "extended-results.json"
        } else {
            "results.json"
        }),
        serde_json::to_vec_pretty(&rows)?,
    )?;
    Ok(())
}
