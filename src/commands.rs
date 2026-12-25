use crate::discover_config;
use sha2::{Digest, Sha256};
use std::{
    env, fs,
    io::{self, Write},
    path::{Path, PathBuf},
    process::Command,
    thread,
    time::Duration,
};

const DEFAULTS: &str = "# chartfmt formatting options\nindent_size = 2\nhelper_indent_size = 2\npartial_writes = true\n# exclude = [\"templates/generated/**\"]\n";

pub fn init(dir: &Path) -> io::Result<()> {
    let path = dir.join(".chartfmt.toml");
    let mut file = fs::File::create_new(&path)?;
    file.write_all(DEFAULTS.as_bytes())?;
    println!("Created {}", path.display());
    Ok(())
}

pub fn doctor(dir: &Path) -> io::Result<()> {
    let dir = dir.canonicalize()?;
    if !dir.is_dir() {
        return Err(io::Error::other("expected a directory"));
    }
    println!(
        "chartfmt {} ({} {})",
        env!("CARGO_PKG_VERSION"),
        env::consts::OS,
        env::consts::ARCH
    );
    println!("Binary: {}", env::current_exe()?.display());
    for (tool, args) in [
        ("git", &["--version"][..]),
        ("helm", &["version", "--short"][..]),
    ] {
        let output = Command::new(tool)
            .args(args)
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
            .unwrap_or_else(|| "unavailable".into());
        println!("{tool} (optional): {output}");
    }
    println!("Directory: {}", dir.display());
    let file = dir.join("Chart.yaml");
    let config = discover_config(
        file.to_str()
            .ok_or_else(|| io::Error::other("non-UTF-8 path"))?,
    )
    .map_err(io::Error::other)?;
    if let Some(c) = &config {
        println!("Config: {}", c.path.display());
    } else {
        println!("Config: built-in defaults. Run chartfmt --init to create .chartfmt.toml.");
    }
    let format = config.as_ref().map(|c| c.format).unwrap_or_default();
    println!("Settings:");
    println!("  indent_size: {}", format.indent_size());
    println!("  helper_indent_size: {}", format.helper_indent_size());
    println!("  partial_writes: {}", format.partial_writes);
    let excludes: Vec<_> = config
        .as_ref()
        .map(|c| c.exclude_patterns().collect())
        .unwrap_or_default();
    if excludes.is_empty() {
        println!("Exclude: none");
    } else {
        println!("Exclude:");
        for pattern in excludes {
            println!("  {pattern}");
        }
    }
    println!(
        "Chart: {}",
        if file.is_file() && dir.join("templates").is_dir() {
            "detected"
        } else {
            "no Chart.yaml with templates/ here. Try --recursive --check to search subdirectories."
        }
    );
    Ok(())
}

pub fn chart_helpers(path: &Path) -> chartfmt::ChartHelpers {
    chart_helpers_with_digest(path, None)
}

pub fn chart_helpers_with_digest(
    path: &Path,
    mut digest: Option<&mut Sha256>,
) -> chartfmt::ChartHelpers {
    let mut helpers = chartfmt::ChartHelpers::default();
    let Some(templates) = path
        .ancestors()
        .find(|dir| dir.file_name().is_some_and(|name| name == "templates"))
    else {
        return helpers;
    };
    let mut files = Vec::new();
    if crate::discover(templates, &mut files).is_err() {
        helpers.invalidate();
        if let Some(digest) = digest.as_mut() {
            digest.update(b"unreadable");
        }
        return helpers;
    }
    files.sort();
    for file in files {
        let helper = Path::new(&file);
        if helper.extension().is_some_and(|ext| ext == "tpl") {
            match fs::read_to_string(helper) {
                Ok(src) => {
                    if let Some(digest) = digest.as_mut() {
                        digest.update(Sha256::digest(src.as_bytes()));
                    }
                    helpers.add(&src);
                }
                Err(_) => {
                    helpers.invalidate();
                    if let Some(digest) = digest.as_mut() {
                        digest.update(b"unreadable");
                    }
                    break;
                }
            }
        }
    }
    helpers
}

pub fn markdown(path: &Path) -> bool {
    path.file_name().and_then(|n| n.to_str()).is_some_and(|s| {
        let name = s.to_ascii_lowercase();
        name.ends_with(".md.gotmpl") || name.ends_with(".markdown.gotmpl")
    })
}

fn find_charts(dir: &Path, roots: &mut Vec<String>) -> io::Result<()> {
    let mut chart = false;
    let mut templates = false;
    let mut children = Vec::new();
    for item in fs::read_dir(dir)? {
        let entry = item?;
        let kind = entry.file_type()?;
        let name = entry.file_name();
        if kind.is_file() && name == "Chart.yaml" {
            chart = true;
        }
        if (kind.is_dir() || kind.is_symlink()) && name == "templates" {
            templates = true;
        }
        if kind.is_dir()
            && !name.to_string_lossy().starts_with('.')
            && name != "target"
            && name != "node_modules"
        {
            children.push(entry.path());
        }
    }
    if chart && templates {
        roots.push(
            dir.to_str()
                .ok_or_else(|| io::Error::other("non-UTF-8 path"))?
                .to_owned(),
        );
    }
    for child in children {
        if !(chart && child.ends_with("templates")) {
            find_charts(&child, roots)?;
        }
    }
    Ok(())
}

pub fn charts(inputs: &[String]) -> io::Result<Vec<String>> {
    let mut roots = Vec::new();
    for input in inputs {
        let start = roots.len();
        find_charts(Path::new(input), &mut roots)?;
        if roots.len() == start {
            return Err(io::Error::other(format!(
                "no charts with templates found in {input}"
            )));
        }
    }
    roots.sort();
    roots.dedup();
    Ok(roots)
}

// Poll content, including the nearest config's ancestors, so a rename, a new
// chart or a same-size save with a coarse timestamp is still detected.
pub struct Watch {
    pub inputs: Vec<String>,
    pub config: Option<PathBuf>,
    pub recursive: bool,
}
impl Watch {
    fn snapshot(
        &self,
        allow_missing: bool,
        saved: &mut std::collections::HashMap<PathBuf, (std::time::SystemTime, u64, [u8; 32])>,
    ) -> io::Result<[u8; 32]> {
        let roots = if self.recursive {
            charts(&self.inputs)?
        } else {
            self.inputs.clone()
        };
        let mut paths = std::collections::BTreeSet::new();
        for root in roots {
            let path = Path::new(&root);
            if path.is_dir() {
                let mut names = vec![];
                crate::discover(&path.join("templates"), &mut names)?;
                paths.extend(names.into_iter().map(PathBuf::from));
            } else {
                paths.insert(path.to_path_buf());
            }
        }
        if let Some(p) = &self.config {
            paths.insert(p.clone());
        } else {
            let mut dirs = std::collections::HashSet::new();
            for file in &paths {
                for dir in std::path::absolute(file)?.ancestors().skip(1) {
                    if !dirs.insert(dir.to_owned()) {
                        break;
                    }
                }
            }
            paths.extend(
                dirs.into_iter()
                    .map(|d| d.join(".chartfmt.toml"))
                    .filter(|p| p.is_file()),
            );
        }
        let mut hash = Sha256::new();
        saved.retain(|p, _| paths.contains(p));
        for path in paths {
            hash.update(path.as_os_str().as_encoded_bytes());
            hash.update([0]);
            // After startup a missing input is a state change. The normal
            // check reports the missing path and still processes its peers.
            let meta = match fs::metadata(&path) {
                Err(e) if allow_missing && e.kind() == io::ErrorKind::NotFound => {
                    saved.remove(&path);
                    hash.update([0]);
                    continue;
                }
                result => result?,
            };
            hash.update([1]);
            let stamp = meta.modified()?;
            let len = meta.len();
            let digest = match saved.get(&path) {
                Some((time, size, d)) if *time == stamp && *size == len => *d,
                _ => {
                    let d = Sha256::digest(fs::read(&path)?).into();
                    saved.insert(path, (stamp, len, d));
                    d
                }
            };
            hash.update(digest);
        }
        Ok(hash.finalize().into())
    }

    pub fn run(self, mut check: impl FnMut()) -> io::Result<()> {
        let mut saved = std::collections::HashMap::new();
        let mut last = self.snapshot(false, &mut saved)?;
        let mut ticks = 0;
        eprintln!("Watching for changes (Ctrl+C to stop)");
        check();
        let mut error = None;
        loop {
            thread::sleep(Duration::from_millis(600));
            ticks += 1;
            if ticks == 10 {
                saved.clear();
                ticks = 0;
            }
            match self.snapshot(true, &mut saved) {
                Ok(now) if now != last || error.is_some() => {
                    last = now;
                    error = None;
                    check();
                }
                Err(e) if error.as_ref() != Some(&e.to_string()) => {
                    eprintln!("watch: {e}");
                    error = Some(e.to_string());
                }
                _ => {}
            }
        }
    }
}
