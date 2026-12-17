# Using chartfmt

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

Preview accepts one file, chart root or stdin. Omit the path or use `-` for stdin alone. Check, diff and write accept multiple paths. Use `--` before paths beginning with a dash. Chart roots select .yaml, .yml, .tpl and .gotmpl files recursively under templates/ in sorted order. Pass Chart.yaml and values.yaml separately. Directory preview includes filename headers. Discovery errors and symlinks under templates stop discovery for that chart.

Use `--yaml-only`, `--changed` or `--changed-since REF` to narrow the input. See [incremental adoption](adoption.md) for Git behavior, CI inputs and examples.

## Configuration

Starting with v0.13.0, chartfmt searches from each file’s directory up through its parents and uses the nearest `.chartfmt.toml`. For stdin it starts in the working directory. Files in one invocation can use different settings. Config files do not merge.

```toml
indent_size = 2
helper_indent_size = 2
partial_writes = true
```

These are the defaults for omitted fields. Both widths accept integers from 1 through 8. The helper width controls standalone left-trimmed actions in helper definitions. Neither setting changes Helm indent arguments. Set `partial_writes = false` to keep incomplete files untouched during writes. Previews still show verified edits.

Use `--config path/to/settings.toml` or `--config chartfmt.example.json` to override discovery for every input. [The JSON example](../chartfmt.example.json) disables partial writes. Invalid settings stop the batch before any writes. The CLI also accepts an optional `exclude` array of config-relative glob patterns. It defaults to an empty array.

## CI and pre-commit

The following examples use the v1.0.0 release. The Action checks a single chart or file. It downloads the matching binary and verifies its SHA-256 with the release manifest. Use a GitHub-hosted runner with Bash, gh and OpenSSL.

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
      - uses: ReachR8/chartfmt@v1.0.0
        with:
          path: charts/my-app
```

For pre-commit, install chartfmt on PATH and add the following to `.pre-commit-config.yaml`. Run `pre-commit install`. The check hook reports problems with staged templates. Switch the ID to `chartfmt` to write changes instead.

```yaml
repos:
  - repo: https://github.com/ReachR8/chartfmt
    rev: v1.0.0
    hooks:
      - id: chartfmt-check
```

## Reading the results

A default preview (no flags) **exits 0 even when files are skipped or partial**. Look for `INCOMPLETE PREVIEW` on stderr and the marked filenames in chart output. Single-file and stdin previews keep stdout usable as template text. Input and I/O errors exit 2. Use `--check` in automation. [Try the PowerShell walkthrough](windows.md).

`--check` and `--diff` leave files untouched. Check exits 0 for clean files, 1 for pending edits and **2 for incomplete work or errors**. Look at each file's status and reason before running `chartfmt ./my-chart --write`. **A write can change files even when it exits 2.** For example, a chart with one fixable helper and one skipped template can have its helper rewritten. Review the result with `git diff`. Setting `partial_writes = false` protects partial files individually, while other files can still change.

The summary counts files discovered during successful input traversal. Fully processed files are clean or changed. Partial and skipped files appear separately. Failures can also refer to input paths that could not be discovered. JSON uses `processed` for the fully processed count. The per-file `changed` flag includes proposed partial edits.

| Status | What happens with --write |
|---|---|
| clean | The file already meets the supported rules |
| changed | The formatter replaces the file with its checked output |
| partial | Only verified documents or prefixes may change |
| skipped | No edits because the formatter could not establish safe boundaries |
| excluded | A configured pattern matched the file. No edits or failure. |
| failed | A read, discovery or write operation failed |

**Partial writes can change a file and return 2.** Preview a diff before writing. Use a clean working tree to review changes. Each changed file is replaced through a temporary file in the same directory. There is no batch rollback.

Check returns 1 for pending changes. Check, write and diff return 2 for incomplete work, taking priority over 1. Preview returns the original content for skips with a warning. Usage and I/O errors return 2. All other successful calls return 0.

Use `--verbose` for per-file messages on stderr. With `--check --json` (or `--json` alone), stdout contains one object with `files`, `summary` and `exit_code`. Each file has a path, status, changed flag and nullable `line`, `action`, `reason` and `hint` fields. The action field shows up to three nearby actions, shortening long text and replacing quoted arguments with `…`. Line numbers are one-based and can point to the start of a construct when the failing branch cannot be isolated. For a possible joined line, inspect the indicated trim and the neighboring YAML. For example, a control line like `{{- with .Values.limit -}}` can remove both surrounding newlines and join the next key to the previous value. Render with the optional value populated to check that branch. The status counts are mutually exclusive. The optional `summary.excluded` count appears when a pattern matches. Excluded files count toward `discovered` and do not count toward `processed`. Files outside a Git or YAML selection do not appear in the report. Partial changes are included under partial.

## Compare Helm renders in a POSIX shell

Install Helm for this optional comparison. From a checkout, run the following in a fresh temporary directory containing a copy of `tests/chart` named `chart`.

```sh
helm template demo ./chart --set enabled=true,extra=false,title=example > before.yaml
chartfmt ./chart --write
helm template demo ./chart --set enabled=true,extra=false,title=example > after.yaml
diff -u before.yaml after.yaml
```

For other charts, install their dependencies and supply all required values with the same test values file on both runs. Use fixed test passwords, existing Secret references or fixed test certificates where the chart supports them. Random passwords and generated certificates can change even on consecutive renders of the original chart. Render twice before formatting to identify that variation. Keep rendered secrets out of version control. The demo produces a spacing diff. Compare parsed YAML for whitespace-only differences and repeat with alternate values to exercise conditionals.
