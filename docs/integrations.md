# Editors and CI

## VS Code

Install [the VSIX and the matching chartfmt binary](https://github.com/ReachR8/chartfmt/releases/tag/v1.1.2). Run **Extensions: Install from VSIX** and open a trusted chart folder. Use **Format Document With…** to select chartfmt. See the [extension guide](../vscode/README.md) for format on save and executable settings. The [Prettier plugin](../prettier-plugin/README.md) remains available for projects using Prettier 3.

## Other language clients

Start `chartfmt --lsp` over standard input and output with full-document synchronization. The server accepts opened, changed and closed buffers, publishes inline diagnostics and responds to document formatting requests. Positions use UTF-16. It reads the nearest config for file URIs and loads sibling `templates/*.tpl` helpers so diagnostics and formatting match a chart check. It returns no edits on a partial, skipped or excluded file.

For example, in Neovim 0.11 or newer, start the client on Helm buffers.

```lua
vim.lsp.config("chartfmt", {
  cmd = { "chartfmt", "--lsp" },
  filetypes = { "helm" },
  root_markers = { "Chart.yaml" },
})
vim.lsp.enable("chartfmt")
```

## GitHub Actions

The [Action](https://github.com/marketplace/actions/chartfmt) checks one chart by default. Enable recursive discovery for a directory of charts. The current release emits file and line annotations by default. Set `annotations: 'false'` for plain logs or when overriding the binary with a version older than 1.1.1.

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
          path: charts
          recursive: 'true'
          yaml-only: 'true'
          config: charts/.chartfmt.toml
```

To integrate an installed binary directly, use `chartfmt --github ./my-chart`. For a SARIF 2.1.0 report, use `chartfmt --sarif ./my-chart > chartfmt.sarif`. These formats imply `--check`. They preserve its exit status, including 2 for incomplete work. Upload the file even when the check reports findings. Use one output format per invocation.

## Containers and GitLab

The GHCR image runs Linux x86-64 binaries as an unprivileged user. The working directory is `/work`. Mount a chart read-only for checks. For writes, map the container user to the owner of the files and use a writable mount.

```sh
docker run --rm -v "$PWD:/work:ro" ghcr.io/reachr8/chartfmt:1.1.2 --check .
docker run --rm --user "$(id -u):$(id -g)" -v "$PWD:/work" ghcr.io/reachr8/chartfmt:1.1.2 --write .
```

The [GitLab job](examples/gitlab-ci.yml) overrides the container entrypoint, checks the charts directory and saves a SARIF artifact on both success and failure. Adjust the directory and stage when merging it into your pipeline.

## Optional formatting pull requests

The [example workflow](examples/format-pr.yml) runs weekly or on manual dispatch from the default branch. Copy it to a chart repository only if maintainers want automated proposals. Enable permission for Actions to create pull requests. Use trusted input on that branch. Set the chart path in both the formatter and Git commands.

It stops on incomplete checks and never merges or force-pushes. An open proposal blocks a second one. Delete its automation branch when closing or merging it so the next run can start fresh. A PR opened with the workflow token may need a maintainer to start CI. Review the diff and compare representative Helm renders before merging.
