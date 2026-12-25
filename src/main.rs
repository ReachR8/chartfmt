mod cache;
mod commands;
mod lsp;
mod output;
mod selection;
use rayon::prelude::*;
use selection::{Changes, Settings};
use sha2::{Digest, Sha256};
use std::io::IsTerminal;
use std::{
    collections::{HashMap, HashSet},
    env, fs,
    io::{self, Read, Write},
    path::Path,
    process::ExitCode,
};
use tempfile::NamedTempFile;

const HELP: &str = "\
Usage: chartfmt [OPTIONS] [FILE_OR_CHART ...]
Preview one chart, file or stdin (default or -). Incomplete previews warn on stderr and exit 0. Use --check for CI.

  --check                   Report files needing formatting without writing
  --write                   Replace changed files, one at a time
  --diff                    Show unified changes without writing
  --yaml-only               Select .yaml and .yml templates only
  --changed                 Select working-tree changes against HEAD and untracked files
  --changed-since REF       Select changes from the merge base of REF and HEAD
  --config PATH             Override .chartfmt.toml discovery with a TOML or JSON file
  --stdin-filepath PATH     Treat stdin as PATH for config, exclude and file type
  --verbose                 Explain file decisions on stderr
  --json                    Machine-readable report (implies --check)
  --recursive               Find charts below each input directory
  --watch                   Recheck on save (use --write to apply changes)
  --jobs N                  Worker threads (1-64, default up to 8)
  --cache                   Reuse clean content fingerprints
  --color MODE              Diff color: auto, always or never
  --github                  GitHub Actions annotations (implies --check)
  --sarif                   SARIF 2.1.0 report (implies --check)
  --init [DIR]              Create .chartfmt.toml without overwriting
  --doctor [DIR]            Show tool versions and config resolution
  --lsp                     Serve the Language Server Protocol over stdio
  --help                    Show this help
  --version                 Show version

Exit 0 clean/success, 1 needs formatting, 2 error or incomplete check.";

fn option_parts(arg: &str) -> (&str, Option<&str>) {
    if let Some((name, value)) = arg.split_once('=')
        && name.starts_with("--")
        && name.len() > 2
    {
        (name, Some(value))
    } else {
        (arg, None)
    }
}

fn take_value(inline: Option<&str>, args: &mut impl Iterator<Item = String>) -> Option<String> {
    inline.map(str::to_owned).or_else(|| args.next())
}

fn helper_file(path: &Path) -> bool {
    path.file_name()
        .and_then(|s| s.to_str())
        .is_some_and(|s| s.starts_with('_') && s.ends_with(".tpl"))
}

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Preview,
    Check,
    Write,
    Diff,
}

fn replace(path: &Path, before: &str, src: &str) -> io::Result<()> {
    let meta = fs::symlink_metadata(path)?;
    if !meta.is_file() || meta.permissions().readonly() {
        return Err(io::Error::other("expected writable regular file"));
    }
    let mut temp = NamedTempFile::new_in(path.parent().unwrap_or(Path::new(".")))?;
    temp.write_all(src.as_bytes())?;
    temp.as_file().set_permissions(meta.permissions())?;
    temp.as_file().sync_all()?;
    if fs::read_to_string(path)? != before {
        return Err(io::Error::other("file changed during formatting"));
    }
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
struct Context {
    helpers: chartfmt::ChartHelpers,
    digest: [u8; 32],
}
struct Analysis {
    src: String,
    report: chartfmt::Report,
    key: Option<[u8; 32]>,
    cached: bool,
}
fn analyze(
    name: &str,
    identity: &str,
    directory: bool,
    config: &chartfmt::Config,
    context: &Context,
    cache: Option<&cache::Cache>,
) -> io::Result<Analysis> {
    let mut src = String::new();
    if name == "-" {
        io::stdin().read_to_string(&mut src)?;
    } else {
        src = fs::read_to_string(name)?;
    }
    let path = Path::new(identity);
    let helper = (directory || name == "-") && helper_file(path);
    let values = (name == "-" || !directory) && selection::values(path);
    let lookup = cache.map(|c| c.lookup(&src, config, (helper, values), &context.digest));
    let cached = lookup.is_some_and(|(_, hit)| hit);
    let report = if cached {
        chartfmt::Report {
            output: src.clone(),
            skipped: false,
            issue: None,
        }
    } else if values {
        chartfmt::analyze_values(&src, config)
    } else if helper {
        chartfmt::analyze_chart_helper(&src, config)
    } else {
        context.helpers.analyze(&src, config)
    };
    Ok(Analysis {
        src,
        report,
        key: lookup.map(|(key, _)| key),
        cached,
    })
}
fn process(
    name: &str,
    mode: Mode,
    directory: bool,
    config: &chartfmt::Config,
    analysis: Analysis,
    color: bool,
) -> io::Result<Value> {
    let Analysis { src, report, .. } = analysis;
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
            replace(Path::new(name), &src, output)?
        }
        Mode::Diff if changed => output::diff(name, &src, output, color)?,
        _ => {}
    }
    Ok(
        json!({"path":name,"status":status,"changed":changed,"action":report.issue.and_then(|d|d.action(&src)),"line":report.issue.map(|d|d.line).or_else(||changed.then(||output::first_change(&src,output))),"reason":report.issue.map(|d|d.reason),"hint":report.issue.map(|d|d.hint())}),
    )
}
fn failure(file: &str, err: io::Error) -> Value {
    json!({"path":file,"status":"failed","changed":false,"action":null,"line":null,"reason":err.to_string(),"hint":null})
}
fn consume_stdin(echo: bool) -> io::Result<()> {
    let mut src = String::new();
    io::stdin().read_to_string(&mut src)?;
    if echo {
        io::stdout().write_all(src.as_bytes())?;
    }
    Ok(())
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
fn finish(result: io::Result<()>) -> ExitCode {
    if let Err(e) = result {
        eprintln!("chartfmt: {e}");
        return 2.into();
    }
    ExitCode::SUCCESS
}
fn command_dir<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
    let first = args.first()?.as_str();
    if first == flag {
        if args.len() > 2 || args.get(1).is_some_and(|s| s.starts_with('-')) {
            None
        } else {
            Some(args.get(1).map_or(".", String::as_str))
        }
    } else {
        first
            .strip_prefix(flag)
            .and_then(|rest| rest.strip_prefix('='))
            .filter(|dir| args.len() == 1 && !dir.is_empty())
    }
}

fn main() -> ExitCode {
    let args: Vec<_> = env::args().skip(1).collect();
    if let Some(dir) = command_dir(&args, "--init") {
        return finish(commands::init(Path::new(dir)));
    }
    if let Some(dir) = command_dir(&args, "--doctor") {
        return finish(commands::doctor(Path::new(dir)));
    }
    match args.first().map(String::as_str) {
        Some("--lsp") if args.len() == 1 || args[1..] == ["--stdio"] => finish(lsp::serve()),
        _ => run(false),
    }
}
fn run(watching: bool) -> ExitCode {
    let mut cache_enabled = false;
    let mut recursive = false;
    let mut watch = false;
    let mut workers = None;
    let mut color = io::stdout().is_terminal() && env::var_os("NO_COLOR").is_none();
    let mut github = false;
    let mut sarif = false;
    let mut yaml_only = false;
    let mut changes = None;
    let mut verbose = false;
    let mut json_output = false;
    let mut mode = Mode::Preview;
    let mut files = Vec::new();
    let mut config = None;
    let mut stdin_filepath = None;
    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        let (flag, inline) = option_parts(&arg);
        match flag {
            "--help" | "-h" if inline.is_none() => {
                println!("{HELP}");
                return ExitCode::SUCCESS;
            }
            "--version" | "-V" if inline.is_none() => {
                println!("chartfmt {}", env!("CARGO_PKG_VERSION"));
                return 0.into();
            }
            "--config" if config.is_none() => {
                let Some(path) = take_value(inline, &mut args).filter(|p| !p.is_empty()) else {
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
            "--stdin-filepath" if stdin_filepath.is_none() => {
                let Some(path) = take_value(inline, &mut args).filter(|p| !p.is_empty()) else {
                    eprintln!("--stdin-filepath needs a path");
                    return 2.into();
                };
                stdin_filepath = Some(path);
            }
            "--cache" if inline.is_none() => cache_enabled = true,
            "--watch" if inline.is_none() => watch = true,
            "--recursive" if inline.is_none() => recursive = true,
            "--github" if inline.is_none() => github = true,
            "--sarif" if inline.is_none() => sarif = true,
            "--jobs" if workers.is_none() => {
                workers = take_value(inline, &mut args)
                    .and_then(|v| v.parse::<usize>().ok())
                    .filter(|n| (1..=64).contains(n));
                if workers.is_none() {
                    eprintln!("--jobs needs an integer from 1 to 64");
                    return 2.into();
                }
            }
            "--color" => match take_value(inline, &mut args).as_deref() {
                Some("always") => color = true,
                Some("never") => color = false,
                Some("auto") => {
                    color = io::stdout().is_terminal() && env::var_os("NO_COLOR").is_none()
                }
                _ => {
                    eprintln!("--color needs auto, always or never");
                    return 2.into();
                }
            },
            "--yaml-only" if inline.is_none() => yaml_only = true,
            "--changed" if inline.is_none() && changes.is_none() => {
                changes = Some(Changes::WorkingTree)
            }
            "--changed-since" if changes.is_none() => {
                let Some(reference) =
                    take_value(inline, &mut args).filter(|r| !r.is_empty() && !r.starts_with('-'))
                else {
                    eprintln!("--changed-since needs a Git reference");
                    return 2.into();
                };
                changes = Some(Changes::Since(reference));
            }
            "--verbose" if inline.is_none() => verbose = true,
            "--json" if inline.is_none() => json_output = true,
            "--diff" if inline.is_none() && mode == Mode::Preview => mode = Mode::Diff,
            "--check" if inline.is_none() && mode == Mode::Preview => mode = Mode::Check,
            "--write" if inline.is_none() && mode == Mode::Preview => mode = Mode::Write,
            "--" if inline.is_none() => {
                files.extend(args);
                break;
            }
            "-" if inline.is_none() => files.push(arg),
            s if s.starts_with('-') => {
                eprintln!("Unknown or conflicting option {arg}\n{HELP}");
                return 2.into();
            }
            _ => files.push(arg),
        }
    }
    if [json_output, github, sarif]
        .into_iter()
        .filter(|&v| v)
        .count()
        > 1
    {
        eprintln!("Choose one of --json, --github or --sarif");
        return 2.into();
    }
    let machine = json_output || github || sarif;
    if (watch || machine) && mode == Mode::Preview {
        mode = Mode::Check;
    }
    if files.is_empty() {
        files.push(
            if stdin_filepath.is_some() {
                "-"
            } else if changes.is_some() || yaml_only || watch || recursive {
                "."
            } else {
                "-"
            }
            .into(),
        )
    }
    if stdin_filepath.is_some() && (files.len() != 1 || files[0] != "-") {
        eprintln!("--stdin-filepath requires stdin");
        return 2.into();
    }
    if files.iter().any(|s| s == "-")
        && (changes.is_some()
            || watch
            || recursive
            || (yaml_only
                && stdin_filepath
                    .as_deref()
                    .is_none_or(|path| !selection::yaml(Path::new(path)))))
    {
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

    if machine && mode != Mode::Check {
        eprintln!("--json, --sarif and --github require --check");
        return 2.into();
    }
    if watch && !watching {
        if machine || changes.is_some() {
            eprintln!("--watch requires local paths and human-readable output");
            return 2.into();
        }
        let watcher = commands::Watch {
            inputs: files,
            config: config.map(|c| c.path),
            recursive,
        };
        return finish(watcher.run(|| {
            let _ = run(true);
        }));
    }
    let mut rows = vec![];
    if recursive {
        let mut charts = Vec::new();
        for input in &files {
            match commands::charts(std::slice::from_ref(input)) {
                Ok(found) => charts.extend(found),
                Err(e) => rows.push(failure(input, e)),
            }
        }
        charts.sort();
        charts.dedup();
        files = charts;
    }
    let mut jobs = Vec::new();
    let mut contexts = Vec::new();
    let mut seen = HashSet::new();
    let mut settings_cache = HashMap::new();
    let mut changes_cache = HashMap::new();
    let mut excluded = 0;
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
            let yaml_path = if input == "-" {
                Path::new(stdin_filepath.as_deref().unwrap_or("-"))
            } else {
                path
            };
            if yaml_only && !selection::yaml(yaml_path) {
                eprintln!("--yaml-only requires a YAML file or chart: {input}");
                return 2.into();
            }
            paths.push(input.clone())
        }
        let root = if dir {
            path
        } else if input == "-" {
            Path::new(stdin_filepath.as_deref().unwrap_or("-"))
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or(Path::new("."))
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
        let mut digest = Sha256::new();
        for file in paths {
            let identity = if file == "-" {
                stdin_filepath.clone().unwrap_or_else(|| file.clone())
            } else {
                file.clone()
            };
            let path = Path::new(&identity);
            let helper = (dir && path.extension().is_some_and(|e| e == "tpl"))
                || (file == "-" && helper_file(path));
            let wanted = (!yaml_only || selection::yaml(path))
                && selected
                    .as_ref()
                    .is_none_or(|set| set.contains(path.strip_prefix(".").unwrap_or(path)));
            if !wanted && !helper {
                continue;
            }
            if commands::markdown(path) {
                if wanted {
                    excluded += 1;
                    if file == "-"
                        && let Err(e) = consume_stdin(mode == Mode::Preview && !machine)
                    {
                        rows.push(failure(&identity, e));
                        continue;
                    }
                    rows.push(json!({"path":identity,"status":"excluded","changed":false,"action":null,"line":null,"reason":null,"hint":"Markdown template"}));
                    if verbose {
                        eprintln!("{identity}: Markdown template");
                    }
                }
                continue;
            }
            let settings = if let Some(c) = config.as_ref() {
                Some(c)
            } else {
                let parent = path.parent().unwrap_or(Path::new("")).to_owned();
                match settings_cache
                    .entry(parent)
                    .or_insert_with(|| discover_config(&identity))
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
                            if file == "-"
                                && let Err(e) = consume_stdin(mode == Mode::Preview && !machine)
                            {
                                rows.push(failure(&identity, e));
                                continue;
                            }
                            rows.push(json!({"path":identity,"status":"excluded","changed":false,"action":null,"line":null,"reason":null,"hint":null}));
                        }
                        continue;
                    }
                    Err(e) => {
                        rows.push(failure(&identity, e));
                        continue;
                    }
                    _ => {}
                }
            }
            // Helpers are read-only context when filtering YAML or Git paths.
            if helper && file != "-" {
                match fs::read_to_string(path) {
                    Ok(src) => {
                        if cache_enabled {
                            digest.update(Sha256::digest(src.as_bytes()));
                        }
                        helpers.add(&src);
                    }
                    Err(e) => {
                        rows.push(failure(&file, e));
                        // Do not infer uniqueness from an incomplete helper index.
                        helpers.invalidate();
                        if cache_enabled {
                            digest.update(b"unreadable");
                        }
                        continue;
                    }
                }
            }
            if !wanted
                || ((changes.is_some() || recursive || mode == Mode::Write)
                    && !seen.insert(fs::canonicalize(path).unwrap_or_else(|_| path.to_owned())))
            {
                continue;
            }
            jobs.push((
                file,
                identity,
                dir,
                settings.map(|c| c.format).unwrap_or_default(),
                contexts.len(),
            ));
        }
        if !dir && let Some(path) = stdin_filepath.as_deref() {
            helpers = if cache_enabled {
                commands::chart_helpers_with_digest(Path::new(path), Some(&mut digest))
            } else {
                commands::chart_helpers(Path::new(path))
            };
        }
        contexts.push(Context {
            helpers,
            digest: digest.finalize().into(),
        });
    }
    let discovered = jobs.len() + excluded;
    let mut cache = if cache_enabled {
        match cache::Cache::open() {
            Ok(c) => Some(c),
            Err(e) => return finish(Err(e)),
        }
    } else {
        None
    };
    let workers = workers
        .unwrap_or_else(|| std::thread::available_parallelism().map_or(1, |n| n.get().min(8)))
        .min(jobs.len().max(1));
    let pool = if workers == 1 {
        None
    } else {
        match rayon::ThreadPoolBuilder::new().num_threads(workers).build() {
            Ok(p) => Some(p),
            Err(e) => return finish(Err(io::Error::other(e))),
        }
    };
    // Bound live source buffers and serialize all output and writes in input order.
    for batch in jobs.chunks(workers * 2) {
        let inspect = |i: usize| {
            let (file, identity, dir, settings, index) = &batch[i];
            analyze(
                file,
                identity,
                *dir,
                settings,
                &contexts[*index],
                cache.as_ref(),
            )
        };
        let results: Vec<_> = if let Some(pool) = &pool {
            pool.install(|| (0..batch.len()).into_par_iter().map(inspect).collect())
        } else {
            (0..batch.len()).map(inspect).collect()
        };
        for ((_file, identity, dir, settings, _), analysis) in batch.iter().zip(results) {
            let row = analysis.and_then(|a| {
                if a.cached && verbose {
                    eprintln!("{identity}: cache hit");
                }
                if a.src == a.report.output
                    && a.report.issue.is_none()
                    && let (Some(cache), Some(key)) = (&mut cache, a.key)
                {
                    cache.remember(key);
                }
                process(identity, mode, *dir, settings, a, color)
            });
            rows.push(row.unwrap_or_else(|e| failure(identity, e)));
        }
    }
    if let Some(cache) = cache
        && let Err(e) = cache.save()
    {
        return finish(Err(e));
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
        if !machine || verbose {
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
    if github || sarif {
        let printed = if github {
            output::github(&rows)
        } else {
            output::sarif(&rows)
        };
        if printed.is_err() {
            return 2.into();
        }
    } else if json_output {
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
            eprintln!("{excluded} excluded by configuration or file type");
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
