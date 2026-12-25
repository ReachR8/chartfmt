# Adopt chartfmt incrementally

Start with a small diff. The same commands work in Bash and PowerShell from a chart root.

```sh
chartfmt --yaml-only --diff .
chartfmt --check -- templates/service.yaml
chartfmt --write -- templates/service.yaml
git diff --check
git diff
```

`--yaml-only` selects .yaml and .yml under templates/ and rejects explicitly supplied files with other extensions. A chart can use local .tpl definitions as read-only context. Helpers are never formatted or written in this mode. Passing a YAML file directly still works for values files.

## Check just the files you touched

```sh
chartfmt --changed --yaml-only --diff .
chartfmt --changed --yaml-only --check .
chartfmt --changed-since origin/main --yaml-only --check .
```

- `--changed` compares the working tree with HEAD. It picks up staged and unstaged changes as well as untracked, nonignored files.
- `--changed-since REF` compares the working tree with the merge base of HEAD and REF. Use this on a feature branch to include committed changes. Fetch both histories first.
- Either flag reads the current file on disk, including unstaged edits. Writes format the whole selected file and leave the index alone. Deleted paths are ignored and renamed files use their current paths.
- A selection with no eligible files succeeds. A missing Git executable, repository, HEAD, reference or merge base produces exit code 2. Git is optional for other commands.

When a selection flag is used without a path, chartfmt assumes the current chart directory. Selection flags require real paths. Plain `chartfmt` continues to read stdin. Use `--json` to inspect the selection or `--verbose` to see file decisions.

## Exclude generated files

Set patterns in the nearest .chartfmt.toml using forward slashes relative to that file.

```toml
exclude = ["templates/generated/**", "templates/**/vendor-*.yaml", "templates/_helpers.tpl"]
partial_writes = false
```

A single wildcard stays within a path component. A double wildcard matches across directories. Invalid patterns stop the batch before writes. Exclusions apply to explicitly named files too. An excluded input has status `excluded` and does not cause exit code 2. The CLI still checks for discovery errors and symlinks. Pass `--stdin-filepath PATH` with stdin so editors can apply the same exclude patterns.

## Check a pull request

```yaml
name: Chart formatting
on: pull_request
permissions:
  contents: read
jobs:
  format:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v7
        with:
          fetch-depth: 0
      - uses: ReachR8/chartfmt@v1.1.2
        with:
          path: charts/my-app
          yaml-only: true
          changed-since: ${{ github.event.pull_request.base.sha }}
          config: charts/my-app/.chartfmt.toml
```

The Action checks one chart or file by default. Set `recursive: 'true'` to discover charts below a directory. Omit both filters for a full check. Use v1.0.0 or newer for these inputs. Regularly run a full check too, especially after changing shared helpers, values or configuration. A Git filter checks paths only and does not follow Helm dependencies.

A formatting check does not run Helm. Compare [rendered manifests](usage.md#compare-helm-renders-in-a-posix-shell) with representative values before merging.
