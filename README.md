# chartfmt

A Rust CLI for formatting YAML in Helm charts. Preview is the default. Only `--write` changes files. Helm is optional for normal use.

## Installation

Install from crates.io with Cargo.

```sh
cargo install chartfmt
```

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

## Configuration

Pass a JSON file explicitly with `chartfmt --config chartfmt.example.json --diff tests/chart`. The [example](chartfmt.example.json) disables partial writes. Without a config file or when a field is omitted, these defaults apply.

```json
{
  "indent_size": 2,
  "helper_indent_size": 2,
  "partial_writes": true
}
```

Both widths accept integers from 1 through 8. The first sets YAML nesting depth in spaces. The second controls standalone left-trimmed actions in helper definitions. Neither changes explicit Helm indent or nindent arguments. With partial_writes set to false, a partial file stays untouched during --write, but previews still show possible edits and the command still reports incomplete work. Unknown keys and invalid settings stop processing before any file edits. No configuration is loaded automatically.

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

Use `--verbose` for per-file messages on stderr. With `--check --json`, stdout contains one object with `files`, `summary` and `exit_code`. Each file has a path, status, changed flag and nullable `line`, `reason` and `hint` fields. Line numbers are one-based and can point to the start of a construct when the failing branch cannot be isolated. The five status counts are mutually exclusive. Partial changes are included under partial.

## Compatibility

| Syntax | Behavior |
|---|---|
| Plain YAML mappings and lists | Configurable indentation and normalized separators |
| Quoted keys, single-line flow collections, comments | Preserve spelling, collection interiors and comments |
| Literal and folded blocks | Preserve body bytes and indentation |
| Bare fields, named include/template calls, quoted interpolation, multiple scalar actions | Keep dynamic lines intact and compare YAML with placeholder values |
| Simple quoted pipelines | Normalize surrounding YAML spacing while copying action bytes |
| if, else if, else, with, comparisons and boolean expressions | Check bounded branch combinations |
| Dynamic block keys | Preserve literal and folded scalar bodies under simple `.Values` keys and bound range keys, including .yaml, .yml and .json suffixes |
| Standalone `tpl` | Recognize an entire range of documents separated by `---` with a single call or two conditional arms. Keep the source unchanged and use a placeholder for generated YAML. Runtime content still needs Helm verification. |
| Wrapped plain YAML values | Preserve indented alphanumeric continuation lines and verify the parsed scalar |
| Leading right trim | Allow a leading guard before a column-one comment or document marker |
| Function calls | Recognize scalar `b64enc`, `and`, `or` and pipelines using `split` or `fromYamlArray` |
| Variable bindings, parentheses and pipelines | Recognize common forms including `required`, `quote`, parenthesized `lookup` and compact `|nindent` without evaluating functions |
| Single-line mapping values containing if/else/end | Check the possible branches while keeping the original line intact |
| Map ranges with a variable key and a quoted value | Preserve the entry and model distinct repeated keys |
| Nested list ranges | Model empty, single and repeated output |
| indent and nindent helpers | Preserve source indentation and model generated content |
| Dedicated define files | Indent standalone left-trimmed actions by two spaces per nesting level. Preserve literal output and untrimmed actions |
| Mixed definitions and YAML | Keep definition bodies protected |
| Multiline comments, assignments, conditions and supported pipelines | Check a single-line projection and restore original action bytes including CRLF |
| Multiline raw strings outside helpers, unsafe trims, unrecognized expressions | Partial or skipped with diagnostics |

Simple YAML templates containing only supported whole-value quote pipelines can be reindented. Templates with generated structure and files with block scalars retain leading columns. In dedicated helper files only leading spaces before standalone `{{-` actions can change. Each edit must preserve the exact action sequence and every literal segment after accounting for left trim. This checks source preservation without evaluating every helper. The formatter does not rewrite YAML-like text inside helper definitions. Input must be UTF-8. The formatter preserves line endings and the presence or absence of a final newline.

The scanner records original action text, byte columns, line numbers and trim markers. A block stack checks nesting. YAML parser events must agree before and after a full YAML edit. When both single-line arms of an if/else produce identical YAML for validation, the checker visits that projection once. For trimmed include actions under a simple nested key, the action column must match the indent width. The checker models empty, inline and nested mapping output. The model skips decisions under inactive guards and checks up to 2,048 reachable paths within an 8 MiB expansion budget. When a template exceeds that path limit, the checker looks for consecutive optional fields with distinct simple keys at the same nested indentation. It checks these groups with all fields present and all absent instead of enumerating every subset. This applies to scalar projections and keys with one helper child. Unknown continuations or a possible deeper successor prevent grouping. For large templates that need no edits, the checker can also validate individual projected lines and track open mappings, sequences and pending values through branches. It merges matching states and checks ranges with zero, one and two iterations. Edits still require complete before and after projections. Helpers next to list items can contribute sequence elements. A single inline value can contain up to ten conditional decisions. It samples range repetition and substitutes values for dynamic output. It cannot guarantee equivalence for arbitrary Go templates or runtime inputs. The formatter is not a Helm validator.

When full verification fails, partial mode can format a contiguous group of simple root-level scalar mappings before the first uncertain boundary, including after recognized leading guards or definitions. In templated streams, edits can resume in a new document after a standalone `---` outside actions, blocks and adjacent trim markers. Diagnostics identify the first incomplete document. Malformed block nesting, unfinished strings and unsafe boundary cases skip the file. The Rust library exposes `format` for full results only and `analyze` for CLI-style results with a diagnostic.

## Benchmark

The original three-chart trial includes all 93 .yaml files. Full support grew from 23 to 87 files, and from 1 to 49 of the 54 templates. The original set includes Podinfo, Alertmanager and Prometheus Blackbox Exporter. The expanded set also includes Grafana, Argo CD, cert-manager, ingress-nginx and External Secrets. The twelve-chart run adds Prometheus Node Exporter, kube-state-metrics, Prometheus Adapter and Prometheus Pushgateway.

| Corpus | Full | Partial | Skipped | Total |
|---|---:|---:|---:|---:|
| Original templates | 49 | 3 | 2 | 54 |
| Original other YAML | 38 | 0 | 1 | 39 |
| **Original total** | **87** | **3** | **3** | **93** |
| Eight charts | 503 | 26 | 26 | 555 |
| Twelve charts, templates | 352 | 33 | 21 | 406 |
| Twelve charts, other YAML | 262 | 0 | 4 | 266 |
| Twelve charts, helpers | 16 | 0 | 5 | 21 |
| **Twelve charts, total** | **630** | **33** | **30** | **693** |

Full coverage rose from 586 to 630 files across twelve charts. Coverage on the original eight rose from 465 to 503 (90.6%). The five remaining helper skips are four Markdown .gotmpl files and one External Secrets .tpl containing a stray comment terminator outside a definition.

Full counts include files already clean. Partial results never count as full. The expanded corpus counts .tpl and .gotmpl as helpers and separates YAML by whether it lives under templates/. Other YAML includes values, metadata, CI examples and test cases. The expanded trial includes the original charts.

In one local Windows release run, check batches took 931 ms for the eight charts and 1,089 ms for all twelve. Timings vary by machine and cache state. Leading reasons for incomplete results were unsupported actions or trims (13), branch limits (10) and unsafe right trims (9). All 693 outputs were stable on a second pass.

## Development and testing

Run from the project root using Cargo, Git, PowerShell 7 and Helm. Set HELM to an executable path if needed.

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo test --locked --test helm -- --ignored
cargo build --release --locked
pwsh -File bench/run.ps1
cargo test --locked --test real -- --ignored
```

The [benchmark runner](bench/run.ps1) downloads [pinned chart revisions](bench/charts.json) into target/bench and writes results.json there. Use `-Offline` to reuse them. Time includes CLI startup and JSON decoding. Run the benchmark again after changing the release build.

The corpus test requires at least 90% full support on the pinned 693 files. It compares the CLI and library classifications and checks changed values.yaml files by rendering a digest of the values loaded by Helm. The Helm tests compare parsed manifests across alternate values. The corpus test isolates all 13 changed YAML templates with their upstream helpers and values, synthetic chart metadata and two configurations per template. It normalizes Podinfo's random five-character test name suffix. This checks the affected templates independently of unrelated dependencies and hooks. A separate Helm test renders the first named definition in each of the 16 supported helper files with two value sets and compares base64-encoded output so whitespace differences remain visible. The GitHub Actions workflow includes these checks.

