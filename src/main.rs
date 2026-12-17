mod selection;
use selection::{Changes, Settings};
use std::{
    collections::{HashMap, HashSet},
    env, fs,
    io::{self, Read, Write},
    path::Path,
    process::ExitCode,
};
use tempfile::NamedTempFile;

const HELP: &str =
    "Usage: chartfmt [--check | --write | --diff] [--yaml-only] [--changed | --changed-since REF] [--config PATH] [--verbose] [--json] [FILE_OR_CHART ...]
Preview one chart, file or stdin (default or -). Incomplete previews warn on stderr and exit 0. Use --check for CI.
--yaml-only      Select .yaml and .yml templates only
--changed        Select working-tree changes against HEAD and untracked files
--changed-since REF  Select changes from the merge base of REF and HEAD
--config PATH  Override .chartfmt.toml discovery with a TOML or JSON file\n--diff     Show unified changes without writing
--json     Machine-readable report (implies --check)
--verbose  Explain file decisions on stderr
--version  Show version
--check    Report files needing formatting without writing
--write    Replace changed files, one at a time
Exit 0 clean/success, 1 needs formatting, 2 error or incomplete check.";

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Preview,
    Check,
    Write,
    Diff,
}

fn replace(path: &Path, src: &str) -> io::Result<()> {
    let meta = fs::symlink_metadata(path)?;
    if !meta.is_file() || meta.permissions().readonly() {
        return Err(io::Error::other("expected writable regular file"));
    }
    let mut temp = NamedTempFile::new_in(path.parent().unwrap_or(Path::new(".")))?;
    temp.write_all(src.as_bytes())?;
    temp.as_file().set_permissions(meta.permissions())?;
    temp.as_file().sync_all()?;
    temp.persist(path)?;
    Ok(())
}

fn discover(path: &Path, files: &mut Vec<String>) -> io::Result<()> {
    if !fs::symlink_metadata(path)?.is_dir() {
        return Err(io::Error::other(format!(
            "expected templates directory {}",
            path.display()
        )));
    }
    for entry in fs::read_dir(path)? {
        let entry = entry?;
        let child = entry.path();
        let kind = entry.file_type()?;
        if kind.is_symlink() {
            return Err(io::Error::other(format!(
                "symlink in templates: {}",
                child.display()
            )));
        }
        if kind.is_dir() {
            discover(&child, files)?
        } else if kind.is_file()
            && matches!(
                child.extension().and_then(|s| s.to_str()),
                Some("yaml" | "yml" | "tpl" | "gotmpl")
            )
        {
            files.push(
                child
                    .into_os_string()
                    .into_string()
                    .map_err(|_| io::Error::other("non-UTF-8 path"))?,
            );
        }
    }
    Ok(())
}

use serde_json::{Value, json};
use similar::TextDiff;
fn process(
    name: &str,
    mode: Mode,
    directory: bool,
    config: &chartfmt::Config,
    helpers: &chartfmt::ChartHelpers,
) -> io::Result<Value> {
    let mut src = String::new();
    if name == "-" {
        io::stdin().read_to_string(&mut src)?;
    } else {
        src = fs::read_to_string(name)?;
    }
    let report = if directory
        && Path::new(name)
            .file_name()
            .and_then(|s| s.to_str())
            .is_some_and(|s| s.starts_with('_') && s.ends_with(".tpl"))
    {
        chartfmt::analyze_chart_helper(&src, config)
    } else {
        helpers.analyze(&src, config)
    };
    let output = &report.output;
    let changed = *output != src;
    let status = if report.skipped {
        "skipped"
    } else if report.issue.is_some() {
        "partial"
    } else if changed {
        "changed"
    } else {
        "clean"
    };
    match mode {
        Mode::Preview => {
            if report.issue.is_some() {
                eprintln!(
                    "WARNING: INCOMPLETE PREVIEW ({status}) {name} — run --check for a strict result"
                );
            }
            let mut out = io::stdout().lock();
            if directory {
                if report.issue.is_some() {
                    writeln!(out, "--- # {name} [INCOMPLETE: {status}]")?;
                } else {
                    writeln!(out, "--- # {name}")?;
                }
            }
            out.write_all(output.as_bytes())?;
            if directory && !output.ends_with('\n') {
                writeln!(out)?;
            }
        }
        Mode::Write if changed && (config.partial_writes || report.issue.is_none()) => {
            replace(Path::new(name), output)?
        }
        Mode::Diff if changed => write!(
            io::stdout(),
            "{}",
            TextDiff::from_lines(src.as_str(), output.as_str())
                .unified_diff()
                .header(&format!("a/{name}"), &format!("b/{name}"))
        )?,
        _ => {}
    }
    Ok(
        json!({"path":name,"status":status,"changed":changed,"action":report.issue.and_then(|d|d.action(&src)),"line":report.issue.map(|d|d.line),"reason":report.issue.map(|d|d.reason),"hint":report.issue.map(|d|d.hint())}),
    )
}
fn failure(file: &str, err: io::Error) -> Value {
    json!({"path":file,"status":"failed","changed":false,"action":null,"line":null,"reason":err.to_string(),"hint":null})
}
fn discover_config(file: &str) -> Result<Option<Settings>, String> {
    let cwd = env::current_dir().map_err(|e| e.to_string())?;
    let input = cwd.join(file);
    let start = if file == "-" {
        cwd.as_path()
    } else {
        input.parent().unwrap_or(&cwd)
    };
    for dir in start.ancestors() {
        let path = dir.join(".chartfmt.toml");
        match fs::symlink_metadata(&path) {
            Ok(_) => {
                return Settings::load(&path)
                    .map(Some)
                    .map_err(|e| format!("{}: {e}", path.display()));
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("{}: {e}", path.display())),
        }
    }
    Ok(None)
}
fn main() -> ExitCode {
    let mut yaml_only = false;
    let mut changes = None;
    let mut verbose = false;
    let mut json_output = false;
    let mut mode = Mode::Preview;
    let mut files = Vec::new();
    let mut config = None;
    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--help" | "-h" => {
                println!("{HELP}");
                return ExitCode::SUCCESS;
            }
            "--version" | "-V" => {
                println!("chartfmt {}", env!("CARGO_PKG_VERSION"));
                return 0.into();
            }
            "--config" if config.is_none() => {
                let Some(path) = args.next() else {
                    eprintln!("--config needs a path");
                    return 2.into();
                };
                match Settings::load(Path::new(&path)) {
                    Ok(c) => config = Some(c),
                    Err(e) => {
                        eprintln!("{path}: {e}");
                        return 2.into();
                    }
                }
            }
            "--yaml-only" => yaml_only = true,
            "--changed" if changes.is_none() => changes = Some(Changes::WorkingTree),
            "--changed-since" if changes.is_none() => {
                let Some(reference) = args.next().filter(|r| !r.is_empty() && !r.starts_with('-'))
                else {
                    eprintln!("--changed-since needs a Git reference");
                    return 2.into();
                };
                changes = Some(Changes::Since(reference));
            }
            "--verbose" => verbose = true,
            "--json" => json_output = true,
            "--diff" if mode == Mode::Preview => mode = Mode::Diff,
            "--check" if mode == Mode::Preview => mode = Mode::Check,
            "--write" if mode == Mode::Preview => mode = Mode::Write,
            "--" => {
                files.extend(args);
                break;
            }
            "-" => files.push(arg),
            s if s.starts_with('-') => {
                eprintln!("Unknown or conflicting option {arg}\n{HELP}");
                return 2.into();
            }
            _ => files.push(arg),
        }
    }
    if json_output && mode == Mode::Preview {
        mode = Mode::Check;
    }
    if files.is_empty() {
        files.push(
            if changes.is_some() || yaml_only {
                "."
            } else {
                "-"
            }
            .into(),
        )
    }
    if (changes.is_some() || yaml_only) && files.iter().any(|s| s == "-") {
        eprintln!("File selection requires paths, not stdin");
        return 2.into();
    }
    if (mode == Mode::Preview && files.len() != 1)
        || (files.iter().any(|s| s == "-") && (mode == Mode::Write || files.len() != 1))
    {
        eprintln!(
            "Preview requires one input and --write requires file paths. Use stdin alone.\n{HELP}"
        );
        return 2.into();
    }

    if json_output && mode != Mode::Check {
        eprintln!("--json requires --check");
        return 2.into();
    }
    let mut jobs = Vec::new();
    let mut contexts = Vec::new();
    let mut seen = HashSet::new();
    let mut settings_cache = HashMap::new();
    let mut changes_cache = HashMap::new();
    let mut excluded = 0;
    let mut rows = vec![];
    let mut summary = false;
    for input in files {
        let path = Path::new(&input);
        let dir = if input == "-" {
            false
        } else {
            match fs::metadata(path) {
                Ok(meta) => meta.is_dir(),
                Err(err) => {
                    let err = if err.kind() == io::ErrorKind::NotFound {
                        io::Error::new(err.kind(), "input path does not exist")
                    } else {
                        err
                    };
                    rows.push(failure(&input, err));
                    continue;
                }
            }
        };
        let mut paths = vec![];
        if dir {
            summary = true;
            let templates = path.join("templates");
            if let Err(e) = fs::symlink_metadata(&templates) {
                let err = if e.kind() == io::ErrorKind::NotFound {
                    io::Error::new(
                        e.kind(),
                        "expected a chart root with a templates/ directory",
                    )
                } else {
                    e
                };
                rows.push(failure(&input, err));
                continue;
            }
            if let Err(e) = discover(&templates, &mut paths) {
                rows.push(failure(&input, e));
                continue;
            }
            paths.sort()
        } else {
            if yaml_only && !selection::yaml(path) {
                eprintln!("--yaml-only requires a YAML file or chart: {input}");
                return 2.into();
            }
            paths.push(input.clone())
        }
        let root = if dir {
            path
        } else {
            path.parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or(Path::new("."))
        };
        let selected = if let Some(changes) = &changes {
            let entry = changes_cache
                .entry(root.to_owned())
                .or_insert_with(|| changes.paths(root));
            match entry {
                Ok(set) => Some(set),
                Err(err) => {
                    rows.push(failure(&input, io::Error::other(err.to_string())));
                    continue;
                }
            }
        } else {
            None
        };
        let mut helpers = chartfmt::ChartHelpers::default();
        for file in paths {
            let path = Path::new(&file);
            let helper = dir && path.extension().is_some_and(|e| e == "tpl");
            let wanted = (!yaml_only || selection::yaml(path))
                && selected
                    .as_ref()
                    .is_none_or(|set| set.contains(path.strip_prefix(".").unwrap_or(path)));
            if !wanted && !helper {
                continue;
            }
            let settings = if let Some(c) = config.as_ref() {
                Some(c)
            } else {
                let parent = path.parent().unwrap_or(Path::new("")).to_owned();
                match settings_cache
                    .entry(parent)
                    .or_insert_with(|| discover_config(&file))
                {
                    Ok(settings) => settings.as_ref(),
                    Err(e) => {
                        eprintln!("{e}");
                        return 2.into();
                    }
                }
            };
            if let Some(c) = settings {
                match c.excluded(path) {
                    Ok(true) => {
                        if wanted {
                            excluded += 1;
                            rows.push(json!({"path":file,"status":"excluded","changed":false,"action":null,"line":null,"reason":null,"hint":null}));
                        }
                        continue;
                    }
                    Err(e) => {
                        rows.push(failure(&file, e));
                        continue;
                    }
                    _ => {}
                }
            }
            // Helpers are read-only context when filtering YAML or Git paths.
            if helper && let Ok(src) = fs::read_to_string(path) {
                helpers.add(&src);
            }
            if !wanted
                || (changes.is_some()
                    && !seen.insert(fs::canonicalize(path).unwrap_or_else(|_| path.to_owned())))
            {
                continue;
            }
            jobs.push((
                file,
                dir,
                settings.map(|c| c.format).unwrap_or_default(),
                contexts.len(),
            ));
        }
        contexts.push(helpers);
    }
    let discovered = jobs.len() + excluded;
    for (file, dir, settings, index) in jobs {
        rows.push(
            process(&file, mode, dir, &settings, &contexts[index])
                .unwrap_or_else(|e| failure(&file, e)),
        );
    }
    let mut totals = json!({"clean":0,"changed":0,"partial":0,"skipped":0,"failed":0});
    if excluded > 0 {
        totals["excluded"] = json!(0);
    }
    let mut code = 0;
    for row in &rows {
        let status = row["status"].as_str().unwrap();
        let name = row["path"].as_str().unwrap();
        totals[status] = json!(totals[status].as_u64().unwrap() + 1);
        if status == "failed" || (mode != Mode::Preview && matches!(status, "partial" | "skipped"))
        {
            code = 2
        } else if mode == Mode::Check && status == "changed" {
            code = code.max(1)
        }
        if !json_output || verbose {
            if let Some(reason) = row["reason"].as_str() {
                let loc = row["line"]
                    .as_u64()
                    .map(|n| format!(":{n}"))
                    .unwrap_or_default();
                eprintln!("{name}{loc}: {status} ({reason})");
                if let Some(action) = row["action"].as_str() {
                    eprintln!("  Action: {action}");
                }
                if let Some(hint) = row["hint"].as_str() {
                    eprintln!("  {hint}");
                }
            } else if mode == Mode::Check && status == "changed" {
                eprintln!("{name}: needs formatting")
            } else if verbose {
                eprintln!("{name}: {status}")
            }
        }
    }
    if mode == Mode::Preview
        && rows
            .iter()
            .any(|row| matches!(row["status"].as_str(), Some("partial" | "skipped")))
    {
        eprintln!(
            "INCOMPLETE PREVIEW — some input could not be formatted. Use --check to detect incomplete work (exit 2)."
        );
    }
    let processed = totals["clean"].as_u64().unwrap() + totals["changed"].as_u64().unwrap();
    totals["discovered"] = json!(discovered);
    totals["processed"] = json!(processed);
    if json_output {
        if writeln!(
            io::stdout(),
            "{}",
            json!({"files":rows,"summary":totals,"exit_code":code})
        )
        .is_err()
        {
            return 2.into();
        }
    } else if summary || verbose {
        if excluded > 0 {
            eprintln!("{excluded} excluded by configuration");
        }
        let count = |s: &str| totals[s].as_u64().unwrap();
        eprintln!(
            "{discovered} discovered, {processed} fully processed, {} skipped, {} clean, {} changed, {} partial, {} failed",
            count("skipped"),
            count("clean"),
            count("changed"),
            count("partial"),
            count("failed")
        );
    }
    code.into()
}
