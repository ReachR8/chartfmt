use glob::{MatchOptions, Pattern};
use std::{
    collections::HashSet,
    fs, io,
    path::{Path, PathBuf},
    process::Command,
};

pub struct Settings {
    pub format: chartfmt::Config,
    pub path: PathBuf,
    base: PathBuf,
    exclude: Vec<Pattern>,
}

impl Settings {
    pub fn load(path: &Path) -> Result<Self, String> {
        let src = fs::read_to_string(path).map_err(|e| e.to_string())?;
        let mut value: serde_json::Value = if path.extension().is_some_and(|e| e == "toml") {
            toml::from_str(&src).map_err(|e| e.to_string())?
        } else {
            serde_json::from_str(&src).map_err(|e| e.to_string())?
        };
        let mut exclude = Vec::new();
        if let Some(patterns) = value.as_object_mut().and_then(|o| o.remove("exclude")) {
            for entry in patterns
                .as_array()
                .ok_or("exclude must be an array of glob patterns")?
            {
                let raw = entry.as_str().ok_or("exclude entries must be strings")?;
                let relative = raw.strip_prefix("./").unwrap_or(raw);
                if relative.is_empty()
                    || relative.starts_with('/')
                    || relative.contains('\\')
                    || relative.split('/').any(|p| p == "..")
                    || Path::new(relative).is_absolute()
                {
                    return Err(format!(
                        "expected a relative exclude pattern with / separators: {raw}"
                    ));
                }
                exclude.push(
                    Pattern::new(relative)
                        .map_err(|e| format!("invalid exclude pattern {raw}: {e}"))?,
                );
            }
        }
        let base = std::path::absolute(path).map_err(|e| e.to_string())?;
        Ok(Self {
            format: chartfmt::Config::parse(&value.to_string())?,
            path: base.clone(),
            base: base.parent().unwrap().to_owned(),
            exclude,
        })
    }

    pub fn excluded(&self, path: &Path) -> io::Result<bool> {
        if self.exclude.is_empty() || path == Path::new("-") {
            return Ok(false);
        }
        // Editors can open a buffer before its first save.
        let absolute = match fs::canonicalize(path) {
            Ok(p) => p,
            Err(e) if e.kind() == io::ErrorKind::NotFound && path.file_name().is_some() => {
                let resolved = if path.is_absolute() {
                    path.to_owned()
                } else {
                    std::env::current_dir()?.join(path)
                };
                fs::canonicalize(resolved.parent().unwrap_or(Path::new(".")))?
                    .join(resolved.file_name().unwrap())
            }
            Err(e) => return Err(e),
        };
        let base = fs::canonicalize(&self.base)?;
        let Ok(rel) = absolute.strip_prefix(base) else {
            return Ok(false);
        };
        Ok(self.exclude.iter().any(|p| {
            p.matches_path_with(
                rel,
                MatchOptions {
                    require_literal_separator: true,
                    case_sensitive: !cfg!(windows),
                    require_literal_leading_dot: false,
                },
            )
        }))
    }

    pub fn exclude_patterns(&self) -> impl Iterator<Item = &str> {
        self.exclude.iter().map(Pattern::as_str)
    }
}

pub fn values(path: &Path) -> bool {
    if !yaml(path) || path.ancestors().skip(1).any(|p| p.ends_with("templates")) {
        return false;
    }
    matches!(
        path.file_name().and_then(|n| n.to_str()),
        Some("values.yaml" | "values.yml")
    ) || path.ancestors().skip(1).any(|dir| {
        (dir.ends_with("ci") || dir.ends_with("tests"))
            && dir
                .parent()
                .is_some_and(|root| root.join("Chart.yaml").is_file())
    })
}

pub fn yaml(path: &Path) -> bool {
    matches!(
        path.extension().and_then(|s| s.to_str()),
        Some("yaml" | "yml")
    )
}

pub enum Changes {
    WorkingTree,
    Since(String),
}

fn git(root: &Path, args: &[&str]) -> io::Result<String> {
    let out = Command::new("git")
        .current_dir(root)
        .env("GIT_OPTIONAL_LOCKS", "0")
        .args(args)
        .output()
        .map_err(|e| io::Error::other(format!("cannot run git: {e}")))?;
    if !out.status.success() {
        return Err(io::Error::other(format!(
            "git {}: {}",
            args[0],
            String::from_utf8_lossy(&out.stderr).trim()
        )));
    }
    String::from_utf8(out.stdout).map_err(|_| io::Error::other("non-UTF-8 path in git output"))
}

impl Changes {
    // Use NUL-delimited output and keep paths relative to the selected
    // directory, including in nested charts and linked worktrees.
    pub fn paths(&self, root: &Path) -> io::Result<HashSet<PathBuf>> {
        let base = match self {
            Self::WorkingTree => "HEAD".to_string(),
            Self::Since(reference) => {
                let commit = git(
                    root,
                    &[
                        "rev-parse",
                        "--verify",
                        "--end-of-options",
                        &format!("{reference}^{{commit}}"),
                    ],
                )?;
                git(root, &["merge-base", "HEAD", commit.trim()])?
                    .trim()
                    .to_owned()
            }
        };
        let tracked = git(
            root,
            &[
                "diff",
                "--relative",
                "--no-ext-diff",
                "--no-renames",
                "--name-only",
                "-z",
                "--diff-filter=ACMRT",
                &base,
                "--",
                ".",
            ],
        )?;
        let new = git(
            root,
            &[
                "ls-files",
                "--others",
                "--exclude-standard",
                "-z",
                "--",
                ".",
            ],
        )?;
        Ok(tracked
            .split_terminator('\0')
            .chain(new.split_terminator('\0'))
            .map(|s| root.strip_prefix(".").unwrap_or(root).join(s))
            .collect())
    }
}
