# chartfmt

Format Helm charts while preserving Go template expressions and YAML values.

> **Release status** — This checkout targets v0.16.0. Until v0.16.0 appears on [crates.io](https://crates.io/crates/chartfmt), the install command below gets v0.15.0. Earlier development builds also printed 0.15.0. Use the explicit paths in the [Windows walkthrough](#windows-quick-start) to distinguish them.

**Before**

```yaml
apiVersion:    v1
kind:   ConfigMap
metadata:
      name:    {{ .Values.app | quote }}
```

**After**

```yaml
apiVersion: v1
kind: ConfigMap
metadata:
  name: {{ .Values.app | quote }}
```

```sh
cargo install chartfmt --locked
```

Preview is the default. Only `--write` changes files. Helm is optional for normal use.

[Set up VS Code, Zed, Vim, Neovim or the local Prettier 3 plugin](prettier-plugin/README.md).

## First run

Start with a clean working tree and point chartfmt at a chart root containing `templates/`.

```sh
chartfmt ./my-chart --diff
chartfmt ./my-chart --check --json
```

A default preview (no flags) **exits 0 even when files are skipped or partial**. Look for `INCOMPLETE PREVIEW` on stderr and the marked filenames in chart output. Single-file and stdin previews keep stdout usable as template text. Input and I/O errors exit 2. Use `--check` in automation. [Try the PowerShell walkthrough](#windows-quick-start).

Both commands above leave files untouched. Check exits 0 for clean files, 1 for pending edits and **2 for incomplete work or errors**. Look at each file's status and reason before running `chartfmt ./my-chart --write`. **A write can change files even when it exits 2.** For example, a chart with one fixable helper and one skipped template can have its helper rewritten. Review the result with `git diff`. Setting `partial_writes = false` protects partial files individually, while other files can still change.

The summary counts files discovered during successful input traversal. Fully processed files are clean or changed. Partial and skipped files appear separately. Failures can also refer to input paths that could not be discovered. JSON uses `processed` for the fully processed count. The per-file `changed` flag includes proposed partial edits.

## Windows quick start

For a prebuilt binary, see [Installation](#installation). Building from source or installing with Cargo requires these tools.

1. Follow [Microsoft’s Rust setup guide](https://learn.microsoft.com/en-us/windows/dev-environment/rust/setup). For the MSVC toolchain, install Visual Studio Build Tools with **Desktop development with C++**, the MSVC compiler and a Windows SDK.
2. Run [rustup-init](https://rust-lang.org/tools/install/) with the default stable MSVC toolchain. Rustup installs Rust and Cargo together. Install [Git for Windows](https://git-scm.com/download/win) for the checkout and diff examples. Only the render comparison needs Helm.
3. Open a fresh Developer PowerShell for Visual Studio and verify the tools before installing.

```powershell
rustup show active-toolchain
rustc --version
cargo --version
git --version
Get-Command cl.exe, link.exe
```

If the linker is missing, check the C++ workload and SDK in Visual Studio Installer, then reopen Developer PowerShell. Both compiler tools should resolve to the Visual Studio installation.

To install the latest published version and see every matching executable on PATH, run

```powershell
cargo install chartfmt --locked
Get-Command chartfmt -All
chartfmt --version
```

For a reproducible comparison with the old release, install it separately. This leaves your PATH unchanged.

```powershell
$old = Join-Path $env:TEMP ("chartfmt-old-" + [guid]::NewGuid())
cargo install chartfmt --version 0.15.0 --locked --root $old
& "$old\bin\chartfmt.exe" --version
```

To test this checkout, run the following from the repository root. The explicit path selects the local build even when another chartfmt is installed.

```powershell
cargo build --locked
if ($LASTEXITCODE -ne 0) { throw "Build failed" }
$fmt = (Resolve-Path .\target\debug\chartfmt.exe).Path
& $fmt --version
$lab = Join-Path $env:TEMP ("chartfmt-" + [guid]::NewGuid())
New-Item -ItemType Directory -Path $lab | Out-Null
Copy-Item .\tests\chart "$lab\demo" -Recurse
& $fmt "$lab\demo" --diff
& $fmt "$lab\demo" --check --json
```

The included demo needs formatting, so the last command returns 1. Keep this PowerShell session open for the next examples.

### Review a write that exits 2

This exercise uses a separate copy and deliberately adds an unfinished action. The demo YAML can still change. The original copy provides a baseline for reviewing the write.

```powershell
$review = Join-Path $lab "review"
Copy-Item "$lab\demo" $review -Recurse
Set-Content "$review\templates\broken.yaml" 'name: {{ .Values.unclosed' -Encoding ascii
Copy-Item $review "$lab\original" -Recurse

$broken = Join-Path $review "templates\broken.yaml"
$hash = (Get-FileHash $broken).Hash
& $fmt $review --diff
& $fmt $review --write
$writeExit = $LASTEXITCODE
if ((Get-FileHash $broken).Hash -ne $hash) { throw "Skipped file changed" }
"Write exit code = $writeExit"
if ($writeExit -ne 2) { throw "Expected an incomplete write" }

git diff --no-index -- "$lab\original" $review
if ($LASTEXITCODE -gt 1) { throw "Diff failed" }
$report = & $fmt $review --check --json | ConvertFrom-Json
$report.files | Format-Table path, status, line, reason
$report.summary
```

The write returns **2**. Git returns **1** when it finds differences. Review the spacing edits in `demo.yaml` and confirm `broken.yaml` is absent from the diff. The second check still reports the broken file as skipped. Fix the incomplete action before relying on a clean check. In a real Git checkout, use `git diff -- templates` to review unstaged changes against a clean starting point.

PowerShell can create `broken.yaml` with CRLF endings. During `git diff --no-index`, Git may warn that CRLF will be replaced by LF depending on [Git attributes and line-ending settings](https://git-scm.com/docs/gitattributes). The warning describes Git normalization. The comparison leaves both files intact. chartfmt preserves LF and CRLF on edited lines, and the hash check above verifies that the skipped file stayed byte-for-byte identical.

### Compare Helm renders in PowerShell

Install the [Helm CLI](https://helm.sh/docs/intro/install/) and put `helm.exe` on PATH. Use the untouched demo copy from the quick start. The broken example is deliberately separate.

```powershell
$helm = (Get-Command helm.exe -ErrorAction Stop).Source
& $helm version --short
$renderArgs = @("template", "demo", "$lab\demo", "--set", "enabled=true,extra=false,title=example")
$before = & $helm @renderArgs
if ($LASTEXITCODE -ne 0) { throw "Initial render failed" }
& $fmt "$lab\demo" --write
if ($LASTEXITCODE -ne 0) { throw "Review the write before continuing" }
$after = & $helm @renderArgs
if ($LASTEXITCODE -ne 0) { throw "Second render failed" }
Compare-Object -ReferenceObject $before -DifferenceObject $after -CaseSensitive -SyncWindow 0
```

The demo produces spacing differences. `<=` marks lines from the original render and `=>` marks the formatted render. This is a text comparison. Confirm that parsed YAML values and structure agree, especially inside multiline scalars. For other charts supply identical required values and dependencies, and pin test credentials or certificate references. Render the original twice to detect random secrets or generated certificates. Keep rendered secrets out of Git.

## Installation

For a Rust-free install, choose the matching binary from [GitHub Releases](https://github.com/ReachR8/chartfmt/releases) when available. Compare its SHA-256 with the release’s `SHA256SUMS`. Rename it to `chartfmt` (Windows uses `chartfmt.exe`), run `chmod +x chartfmt` on Linux or macOS and put it on your PATH.

To build from a checkout, run `cargo install --path . --locked` from the project root.

## Usage

Try the included chart from a checkout.

```sh
chartfmt --version
chartfmt tests/chart/templates/demo.yaml
chartfmt tests/chart --diff
chartfmt tests/chart --check --verbose
chartfmt tests/chart --check --json
```

The demo deliberately includes a helper definition and unformatted YAML. To try writing a disposable copy in PowerShell, run

```powershell
Copy-Item tests/chart/templates/demo.yaml demo-copy.yaml
chartfmt --write demo-copy.yaml
chartfmt --check demo-copy.yaml
'key:    value' | chartfmt
```

Preview accepts one file, chart root or stdin. Omit the path or use `-` for stdin alone. Check, diff and write accept multiple paths. Use `--` before paths beginning with a dash. Chart roots select .yaml, .yml, .tpl and .gotmpl files recursively under templates/ in sorted order. Pass Chart.yaml and values.yaml separately. Directory preview includes filename headers. Discovery errors and symlinks under templates stop discovery for that chart.

## Compare Helm renders in a POSIX shell

Install Helm for this optional comparison. From a checkout, run the following in a fresh temporary directory containing a copy of `tests/chart` named `chart`.

```sh
helm template demo ./chart --set enabled=true,extra=false,title=example > before.yaml
chartfmt ./chart --write
helm template demo ./chart --set enabled=true,extra=false,title=example > after.yaml
diff -u before.yaml after.yaml
```

For other charts, install their dependencies and supply all required values with the same test values file on both runs. Use fixed test passwords, existing Secret references or fixed test certificates where the chart supports them. Random passwords and generated certificates can change even on consecutive renders of the original chart. Render twice before formatting to identify that variation. Keep rendered secrets out of version control. The demo produces a spacing diff. Compare parsed YAML for whitespace-only differences and repeat with alternate values to exercise conditionals.

## Configuration

Starting with v0.13.0, chartfmt searches from each file’s directory up through its parents and uses the nearest `.chartfmt.toml`. For stdin it starts in the working directory. Files in one invocation can use different settings. Config files do not merge.

```toml
indent_size = 2
helper_indent_size = 2
partial_writes = true
```

These are the defaults for omitted fields. Both widths accept integers from 1 through 8. The helper width controls standalone left-trimmed actions in helper definitions. Neither setting changes Helm indent arguments. Set `partial_writes = false` to keep incomplete files untouched during writes. Previews still show verified edits.

Use `--config path/to/settings.toml` or `--config chartfmt.example.json` to override discovery for every input. [The JSON example](chartfmt.example.json) disables partial writes. Invalid settings stop the batch before any writes.

## CI and pre-commit

The following examples use the v0.15.0 tag and require that release to be published. The Action checks a single chart or file. It downloads the matching binary and verifies its SHA-256 with the release manifest. Use a GitHub-hosted runner with Bash, gh and OpenSSL.

```yaml
name: Check charts
on: [push, pull_request]
permissions:
  contents: read
jobs:
  format:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - uses: ReachR8/chartfmt@v0.15.0
        with:
          path: charts/my-app
```

For pre-commit, install chartfmt on PATH and add the following to `.pre-commit-config.yaml`. Run `pre-commit install`. The check hook reports problems with staged templates. Switch the ID to `chartfmt` to write changes instead.

```yaml
repos:
  - repo: https://github.com/ReachR8/chartfmt
    rev: v0.15.0
    hooks:
      - id: chartfmt-check
```

## Reading the results

| Status | What happens with --write |
|---|---|
| clean | The file already meets the supported rules |
| changed | The formatter replaces the file with its checked output |
| partial | Only verified documents or prefixes may change |
| skipped | No edits because the formatter could not establish safe boundaries |
| failed | A read, discovery or write operation failed |

**Partial writes can change a file and return 2.** Preview a diff before writing. Use a clean working tree to review changes. Each changed file is replaced through a temporary file in the same directory. There is no batch rollback.

Check returns 1 for pending changes. Check, write and diff return 2 for incomplete work, taking priority over 1. Preview returns the original content for skips with a warning. Usage and I/O errors return 2. All other successful calls return 0.

Use `--verbose` for per-file messages on stderr. With `--check --json` (or `--json` alone), stdout contains one object with `files`, `summary` and `exit_code`. Each file has a path, status, changed flag and nullable `line`, `action`, `reason` and `hint` fields. The action field shows up to three nearby actions, shortening long text and replacing quoted arguments with `…`. Line numbers are one-based and can point to the start of a construct when the failing branch cannot be isolated. For a possible joined line, inspect the indicated trim and the neighboring YAML. For example, a control line like `{{- with .Values.limit -}}` can remove both surrounding newlines and join the next key to the previous value. Render with the optional value populated to check that branch. The five status counts are mutually exclusive. Partial changes are included under partial.

## Compatibility

| Syntax | Behavior |
|---|---|
| Plain YAML mappings and lists | Configurable indentation and normalized separators |
| Quoted keys, single-line flow collections, comments | Preserve spelling, collection interiors and comments |
| Literal and folded blocks | Preserve body bytes and indentation. Self-contained template branches and loops in literal blocks stay opaque. |
| Multiline actions and inline `with` values | Preserve action text and analyze the surrounding YAML, including both empty and populated inline branches |
| Bare fields, named include/template calls, quoted interpolation, multiple scalar actions | Keep dynamic lines intact and compare YAML with placeholder values |
| Simple quoted pipelines | Normalize surrounding YAML spacing while copying action bytes |
| if, else if, else, with, comparisons and boolean expressions | Check bounded branch combinations, including compact forms such as `with.Values.extra` |
| Loops over Kubernetes resources | Recognize repeated documents that start with `apiVersion` at a document boundary and end with `---` |
| Keys from a range | Preserve quoted keys with interpolated names and indices. Bare keys and keys indented with `nindent` must match a range key binding. |
| Dynamic block keys | Preserve literal and folded scalar bodies under simple `.Values` keys and bound range keys, including .yaml, .yml and .json suffixes |
| Standalone `tpl` | Recognize an entire range of documents separated by `---` with a single call or two conditional arms. Keep the source unchanged and use a placeholder for generated YAML. Runtime content still needs Helm verification. |
| Simple anchors, aliases and merge keys | Preserve names and compare parsed YAML before and after edits |
| Multiline single-quoted values | Keep indented continuation lines intact and reject ambiguous closing quotes |
| Wrapped plain YAML values | Preserve supported indented continuation lines, including parenthesized descriptions and quoted examples and verify the parsed scalar |
| Leading right trim | Allow a leading guard before a root mapping, column-one comment or document marker |
| Function calls | Recognize scalar `b64enc`, `and`, `or` and pipelines using `split` or `fromYamlArray` |
| Variable bindings, parentheses and pipelines | Recognize common forms including `required`, `quote`, parenthesized `lookup` and compact `|nindent` without evaluating functions |
| Multiline argument lists | Preserve lists with a mandatory quoted first string and comma-prefixed quoted items inside optional branches. |
| Single-line mapping values containing if/else/end | Check the possible branches while keeping the original line intact |
| Map ranges with a variable key and a quoted value | Preserve the entry and model distinct repeated keys |
| Nested list ranges | Model empty, single and repeated output |
| indent and nindent helpers | Preserve source indentation and model generated content |
| Dedicated define files | Indent standalone left-trimmed actions by two spaces per nesting level. Preserve literal output and untrimmed actions |
| Mixed definitions and YAML | Keep definition bodies protected |
| Multiline comments, assignments, conditions and supported pipelines | Check a single-line projection and restore original action bytes including CRLF |
| Multiline raw strings outside helpers, unsafe trims, unrecognized expressions | Partial or skipped with diagnostics |

Simple YAML templates containing only supported whole-value quote pipelines can be reindented. Templates with generated structure and files with block scalars retain leading columns. In dedicated helper files only leading spaces before standalone `{{-` actions can change. Each edit must preserve the exact action sequence and every literal segment after accounting for left trim. This checks source preservation without evaluating every helper. The formatter does not rewrite YAML-like text inside helper definitions. Input must be UTF-8. The formatter preserves line endings and the presence or absence of a final newline.

The scanner records original action text, byte columns, line numbers and trim markers. A block stack checks nesting. YAML parser events must agree before and after a full YAML edit. When both single-line arms of an if/else produce identical YAML for validation, the checker visits that projection once. For trimmed include actions under a simple nested key, the action column must match the indent width. The checker models empty, inline and nested mapping output. The model skips decisions under inactive guards and checks up to 2,048 reachable paths within an 8 MiB expansion budget per side for edits. It checks unchanged inputs one projection at a time with a 64 MiB total work limit. When a template exceeds that path limit, the checker looks for consecutive optional fields with distinct simple keys at the same nested indentation. It checks these groups with all fields present and all absent instead of enumerating every subset. This applies to scalar projections and keys with one helper child. Unknown continuations or a possible deeper successor prevent grouping. For large templates that need no edits, the checker can also validate individual projected lines and track open mappings, sequences and pending values through branches. It merges matching states and checks ranges with zero, one and two iterations. For templates above the path limit, chartfmt also accepts spacing edits in simple sequence entries, boolean fields and literal `apiVersion`/`kind` headers, such as `readOnly:  true` to `readOnly: true`. It checks both versions with the same state tracking and compares YAML parser events for every changed entry. This exception requires simple keys and values, unchanged indentation and unchanged list markers. Helpers next to list items can contribute sequence elements. A single inline value can contain up to ten conditional decisions. It samples range repetition and substitutes values for dynamic output. It cannot guarantee equivalence for arbitrary Go templates or runtime inputs. The formatter is not a Helm validator.

When full verification fails, partial mode can format a contiguous group of simple root-level scalar mappings before the first uncertain boundary, including after recognized leading guards or definitions. In templated streams, edits can resume in a new document after a standalone `---` outside actions, blocks and adjacent trim markers. Diagnostics identify the first incomplete document. Malformed block nesting, unfinished strings and unsafe boundary cases skip the file. The Rust library exposes `format` for full results only and `analyze` for CLI-style results with a diagnostic.

## Benchmark

The original three-chart trial includes all 93 .yaml files. Full support grew from 23 to 92 files, and from 1 to 53 of the 54 templates. The original set includes Podinfo, Alertmanager and Prometheus Blackbox Exporter. The expanded set also includes Grafana, Argo CD, cert-manager, ingress-nginx and External Secrets. The twelve-chart run adds Prometheus Node Exporter, kube-state-metrics, Prometheus Adapter and Prometheus Pushgateway.

| Corpus | Full | Partial | Skipped | Total |
|---|---:|---:|---:|---:|
| Original templates | 53 | 1 | 0 | 54 |
| Original other YAML | 39 | 0 | 0 | 39 |
| **Original total** | **92** | **1** | **0** | **93** |
| Eight charts | 539 | 3 | 13 | 555 |
| Twelve charts, templates | 394 | 4 | 8 | 406 |
| Twelve charts, other YAML | 264 | 0 | 2 | 266 |
| Twelve charts, helpers | 16 | 0 | 5 | 21 |
| **Twelve charts, total** | **674** | **4** | **15** | **693** |

Full coverage rose from 630 to 674 (97.3%) files across twelve charts. Coverage on the original eight rose from 503 to 539 (97.1%). The five remaining helper skips are four Markdown .gotmpl files and one External Secrets .tpl containing a stray comment terminator outside a definition.

The latest run skips cert-manager’s `templates/rbac.yaml` because a right trim could join YAML lines. Earlier runs reported this unchanged file as partial under a generic multiline diagnostic.

Full counts include files already clean. Partial results never count as full. The expanded corpus counts .tpl and .gotmpl as helpers and separates YAML by whether it lives under templates/. Other YAML includes values, metadata, CI examples and test cases. The expanded trial includes the original charts.

In one local Windows release run, check batches took 1,360 ms for the eight charts and 1,529 ms for all twelve. Timings vary by machine and cache state. All 693 outputs were stable on a second pass.

## Reviewing incomplete Helm templates

In Redis PodMonitor, `{{- with .Values.metrics.podMonitor.sampleLimit -}}` removes whitespace on both sides. When the limit is set, the next YAML key can join the previous line. The same applies to `targetLimit`. chartfmt skips this unsafe edit. In a disposable copy, try retaining the newline after each opening action, for example

```yaml
  {{- with .Values.metrics.podMonitor.sampleLimit }}
  sampleLimit: {{ . }}
  {{- end }}
```

Check with both limits unset, each alone and both together. For example, run `helm template demo ./redis --set metrics.enabled=true,metrics.podMonitor.enabled=true,metrics.podMonitor.sampleLimit=10,metrics.podMonitor.targetLimit=20 --show-only templates/podmonitor.yaml`. Review the rendered YAML before accepting a manual change.

MySQL Exporter contains literal `*/}}` lines between named definitions. These are outside Go template actions. Helm does not emit underscore-prefixed helpers as manifests. When checking a chart directory, chartfmt preserves that literal text, verifies indentation edits in `_*.tpl` definitions and reports **partial** (exit 2 for check or write). A standalone file or stdin lacks chart context and still skips these stray markers. Review the surrounding comments before removing any text.

## Development and testing

Run from the project root using Cargo, Git and Helm. Set HELM to an executable path if needed.

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo test --locked --test helm -- --ignored
cargo build --release --locked
cargo run --locked --release --example benchmark
cargo test --locked --test real -- --ignored
```

The [benchmark runner](examples/benchmark.rs) downloads [pinned chart revisions](bench/charts.json) into target/bench and writes results.json there. Add `-- --offline` to reuse them or `-- --cache DIR` to change the cache. The corpus tests use the default cache. The runner uses explicit default settings so local config files cannot skew results. The PowerShell wrapper still accepts `-Offline` and `-Cache`. Time includes CLI startup and JSON decoding. Run the benchmark again after changing the release build.

The corpus test requires at least 90% full support on the pinned 693 files. It compares the CLI and library classifications and checks changed values.yaml files by rendering a digest of the values loaded by Helm. The Helm tests compare parsed manifests across alternate values. The corpus test isolates changed YAML templates with their upstream helpers and values, synthetic chart metadata and two configurations per template. It normalizes Podinfo's random five-character test name suffix. This checks the affected templates independently of unrelated dependencies and hooks. A separate Helm test renders the first named definition in each of the 16 supported helper files with two value sets and compares base64-encoded output so whitespace differences remain visible. The GitHub Actions workflow includes these checks.

## Release builds

The [release workflow](.github/workflows/release.yml) builds Linux x86-64, Windows x86-64 and macOS Intel and Apple Silicon binaries. A manual branch run uploads build artifacts for review. Pushing a version tag matching Cargo.toml creates a draft GitHub release with binaries and SHA-256 checksums. Review the draft before publishing. Publish the crate separately with `cargo publish --locked` after reviewing a dry run.
