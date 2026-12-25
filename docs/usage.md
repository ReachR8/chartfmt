# Using chartfmt

## Installation

For a Rust-free install, choose the matching binary from [GitHub Releases](https://github.com/ReachR8/chartfmt/releases/tag/v1.1.2). Compare its SHA-256 with the release’s `SHA256SUMS`. Rename it to `chartfmt` (Windows uses `chartfmt.exe`), run `chmod +x chartfmt` on Linux or macOS and put it on your PATH.

For a specific GitHub release with mise, run `mise use -g github:ReachR8/chartfmt@1.1.2`. On macOS or Linux x86-64, you can use the custom Homebrew tap.

```sh
brew tap reachr8/chartfmt https://github.com/ReachR8/chartfmt.git
brew install reachr8/chartfmt/chartfmt
```

For a container, see [Docker and GitLab](integrations.md#containers-and-gitlab). For a source install of v1.1.2, use `cargo install --git https://github.com/ReachR8/chartfmt --tag v1.1.2 --locked chartfmt`. The commands `cargo install chartfmt --locked` and `cargo binstall chartfmt` use crates.io metadata, which may refer to an older version. Check with `chartfmt --version`.

To build from a checkout, run `cargo install --path . --locked` from the project root.

## Usage

From the v1.1.2 checkout, try the included chart. The demo needs formatting, so the diff shows edits and exits 0. Both checks exit 1.

```sh
chartfmt --version
chartfmt tests/chart/templates/demo.yaml
chartfmt tests/chart --diff
chartfmt tests/chart --check --verbose
chartfmt tests/chart --check --json
```

Preview accepts one file, chart root or stdin. Omit the path or use `-` for stdin alone. Pass `--stdin-filepath PATH` with stdin so config discovery, `exclude` patterns and `_helpers.tpl` / `values.yaml` detection use that path. Check, diff and write accept multiple paths. `--json` implies `--check`. Use `--` before paths beginning with a dash. Chart roots select .yaml, .yml, .tpl and .gotmpl files recursively under templates/ in sorted order. Pass Chart.yaml and values.yaml separately. Directory preview includes filename headers. Discovery errors and symlinks under templates stop discovery for that chart.

Use `--yaml-only`, `--changed` or `--changed-since REF` to narrow the input. See [incremental adoption](adoption.md) for Git behavior, CI inputs and examples.

## Working across charts

```sh
chartfmt --init
chartfmt --doctor
chartfmt --recursive --check ./charts
chartfmt --recursive --diff --color always ./charts
chartfmt --cache --jobs 4 --check ./my-chart
chartfmt --watch --write ./my-chart
```

- `--init [DIR]` creates a starter `.chartfmt.toml` and refuses to overwrite a file. `--doctor [DIR]` prints the executable path, detected config, resolved settings, active exclude globs and optional Git and Helm versions.
- Value-taking flags accept either `--flag value` or `--flag=value`, including `--jobs=4`, `--color=always`, `--config=PATH`, `--changed-since=REF` and `--stdin-filepath=PATH`.
- `--recursive` finds directories containing both Chart.yaml and templates/. This includes unpacked subcharts. It skips hidden directories, target, node_modules and symlinked directories. A search with no charts fails. Files named `*.md.gotmpl` or `*.markdown.gotmpl` are classified as Markdown and excluded. Plain `.gotmpl` files still use template analysis.
- `--watch` checks once, then polls file metadata every 600 ms. It rereads changed files and config, then refreshes all hashes every tenth poll to catch edits with unchanged sizes and timestamps. Use `--diff` for a preview or `--write` to format on startup and after saves. If a watched file disappears after startup, chartfmt reports the missing path, keeps checking the remaining files and picks up the original path when it returns. Stop with Ctrl+C. Watch mode requires human-readable output and local paths. Git filters are unavailable in watch mode.
- `--jobs 1` runs serially. The default uses up to eight workers. Analysis can run concurrently, and output and writes follow a deterministic order. Choose a limit from 1 to 64.
- `--cache` stores hashes of fully checked clean inputs. A changed executable, formatting config, input type, file content or local helper set invalidates the match. The cache contains no paths or document text. Set `CHARTFMT_CACHE_DIR` to override the default user cache directory. Deleting the cache only affects performance.
- `--color auto` colors diffs in a terminal unless `NO_COLOR` is set. Pass `always` or `never` to override it. Structured reports contain no formatting codes.

## Inline directives

Use standalone YAML comments to preserve the next physical line or a region. The markers stay in the file.

```yaml
# chartfmt-ignore
name:      aligned
# chartfmt-off
first:     one
second:    two
# chartfmt-on
kind:    ConfigMap
```

Only the spacing on `kind` changes here. Protected text still participates in validation. chartfmt keeps YAML indentation fixed in documents with directives so a neighboring edit cannot move a protected child. Pair each off marker with an on marker. Unmatched markers and a final ignore marker without a following line cause a skip. Use config exclusions to leave an unsupported file completely out of a check.

## Configuration

chartfmt searches from each file’s directory up through its parents and uses the nearest `.chartfmt.toml`. For stdin it starts in the working directory unless `--stdin-filepath PATH` is set, in which case discovery starts from that path. Files in one invocation can use different settings. Config files do not merge.

```toml
indent_size = 2
helper_indent_size = 2
partial_writes = true
```

These are the defaults for omitted fields. Both widths accept integers from 1 through 8. The helper width controls standalone left-trimmed actions in helper definitions. Neither setting changes Helm indent arguments. Set `partial_writes = false` to keep incomplete files untouched during writes. Previews still show verified edits.

Use `--config path/to/settings.toml` or `--config chartfmt.example.json` to override discovery for every input. [The JSON example](../chartfmt.example.json) disables partial writes. Invalid settings stop the batch before any writes. The CLI also accepts an optional `exclude` array of config-relative glob patterns. It defaults to an empty array.

## CI and pre-commit

The following examples use the v1.1.2 release. The Action checks a single chart or file by default. Set `config` to pass `--config`. See [CI integrations](integrations.md#github-actions) for recursive checks, annotations, SARIF and GitLab. It downloads the matching binary and verifies its SHA-256 with the release manifest. Use a GitHub-hosted runner with Bash, gh and OpenSSL.

```yaml
name: Check charts
on: [push, pull_request]
permissions:
  contents: read
jobs:
  format:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v7
      - uses: ReachR8/chartfmt@v1.1.2
        with:
          path: charts/my-app
```

For pre-commit, install chartfmt on PATH and add the following to `.pre-commit-config.yaml`. Run `pre-commit install`. The check hook reports problems with staged templates. Switch the ID to `chartfmt` to write changes instead.

```yaml
repos:
  - repo: https://github.com/ReachR8/chartfmt
    rev: v1.1.2
    hooks:
      - id: chartfmt-check
```

## Reading the results

A default preview (no flags) **exits 0 even when files are skipped or partial**. Look for `INCOMPLETE PREVIEW` on stderr and the marked filenames in chart output. Single-file and stdin previews keep stdout usable as template text. Input and I/O errors exit 2. Use `--check` in automation. [Try the PowerShell walkthrough](windows.md).

`--check` and `--diff` leave files untouched. Check exits 0 for clean files, 1 for pending edits and **2 for incomplete work or errors**. Look at each file's status and reason before running `chartfmt ./my-chart --write`. **A write can change files even when it exits 2.** For example, a chart with one fixable helper and one skipped template can have its helper rewritten. Review the result with `git diff`. Setting `partial_writes = false` protects partial files individually, while other files can still change.

The summary counts files after Git and YAML selection, including files excluded by configuration. Fully processed files are clean or changed. Partial and skipped files appear separately. Failures can also refer to input paths that could not be discovered. JSON uses `processed` for the fully processed count. The per-file `changed` flag includes proposed partial edits.

| Status | What happens with --write |
|---|---|
| clean | The file already meets the supported rules |
| changed | The formatter replaces the file with its checked output |
| partial | Verified regions such as documents, prefixes or helper definitions may change unless partial writes are disabled |
| skipped | No edits because the formatter could not establish safe boundaries |
| excluded | A configured pattern matched or the file is a Markdown template. No edits or failure. |
| failed | A read, discovery or write operation failed |

Each changed file is replaced through a temporary file in the same directory. There is no batch rollback.

Diff and write exit 0 on success, even when they find changes. Incomplete checks, diffs and writes exit 2, which takes priority over pending edits.

Use `--verbose` for per-file messages on stderr. With `--check --json` (or `--json` alone), stdout contains one object with `files`, `summary` and `exit_code`. Each file has a path, status, changed flag and nullable `line`, `action`, `reason` and `hint` fields. The action field shows up to three nearby actions, shortening long text and replacing quoted arguments with `…`. Changed files point to the first edit. Line numbers are one-based and can point to the start of a construct when the failing branch cannot be isolated. For a possible joined line, inspect the indicated trim and the neighboring YAML. For example, a control line like `{{- with .Values.limit -}}` can remove both surrounding newlines and join the next key to the previous value. Render with the optional value populated to check that branch. The status counts are mutually exclusive. The optional `summary.excluded` count appears when a pattern or file type excludes a file. Excluded files count toward `discovered` and do not count toward `processed`. Files outside a Git or YAML selection do not appear in the report. Partial changes are included under partial.

## Compare Helm renders in a POSIX shell

Install Helm for this optional comparison. From a checkout, run the following in a fresh temporary directory containing a copy of `tests/chart` named `chart`.

```sh
helm template demo ./chart --set enabled=true,extra=false,title=example > before.yaml
chartfmt ./chart --write
helm template demo ./chart --set enabled=true,extra=false,title=example > after.yaml
diff -u before.yaml after.yaml
```

For other charts, install their dependencies and supply all required values with the same test values file on both runs. Use fixed test passwords, existing Secret references or fixed test certificates where the chart supports them. Random passwords and generated certificates can change even on consecutive renders of the original chart. Render twice before formatting to identify that variation. Keep rendered secrets out of version control. The demo produces a spacing diff. Compare parsed YAML for whitespace-only differences and repeat with alternate values to exercise conditionals.
