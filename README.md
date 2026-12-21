# chartfmt

[![CI](https://github.com/ReachR8/chartfmt/actions/workflows/check.yml/badge.svg?branch=main)](https://github.com/ReachR8/chartfmt/actions/workflows/check.yml)
[![Release](https://img.shields.io/github/v/release/ReachR8/chartfmt)](https://github.com/ReachR8/chartfmt/releases/latest)
[![License](https://img.shields.io/github/license/ReachR8/chartfmt)](LICENSE)
[![Chart files fully checked](https://img.shields.io/badge/chart_files_checked-96.2%25-blue)](docs/development.md#benchmark)

Format Helm charts while preserving Go template expressions and YAML values.

## See it in action

chartfmt formats YAML around Helm actions while keeping the actions intact. This
example uses conditionals and a loop from the [loop test fixture](tests/fixtures/format/loops.in.yaml).

**Before**

```yaml
apiVersion:   v1
kind:   Pod
metadata:
  name:   example
  {{- with .Values.labels }}
  labels:
    {{- toYaml . | nindent 4 }}
  {{- end }}
spec:
  containers:
    - name:   default
      image:   busybox
    {{- range .Values.apps }}
    - name:    {{ .name | quote }}
      image:   busybox
    {{- end }}
```

**After**

```yaml
apiVersion: v1
kind: Pod
metadata:
  name: example
  {{- with .Values.labels }}
  labels:
    {{- toYaml . | nindent 4 }}
  {{- end }}
spec:
  containers:
    - name: default
      image: busybox
    {{- range .Values.apps }}
    - name: {{ .name | quote }}
      image: busybox
    {{- end }}
```

## Install

```sh
mise use -g github:ReachR8/chartfmt
```

Get v1.1.2 from [GitHub Releases](https://github.com/ReachR8/chartfmt/releases/tag/v1.1.2) or use [Homebrew, Cargo or Docker](docs/usage.md#installation). The crate on crates.io can lag GitHub.

## Try it

Preview changes without touching your files. Helm is optional.

```sh
chartfmt ./my-chart --diff
chartfmt ./my-chart --check
```

Apply reviewed changes with `chartfmt ./my-chart --write`. If chartfmt can verify only part of a chart, it can still write safe edits. **Exit code 2 means the run was incomplete or encountered an error.** Review the diff before committing.

## Guides

- [Prebuilt binaries](https://github.com/ReachR8/chartfmt/releases) and [Windows setup](docs/windows.md)
- [Adopt chartfmt incrementally](docs/adoption.md) with YAML-only checks, Git filters and exclusions
- [CLI usage](docs/usage.md), [configuration](docs/usage.md#configuration) and [CI](docs/usage.md#ci-and-pre-commit)
- [VS Code extension and language server](docs/integrations.md) or [Prettier and other editors](prettier-plugin/README.md)
- [GitHub Actions, GitLab CI, SARIF and optional formatting PRs](docs/integrations.md#github-actions)
- [Watch mode, multi-chart checks and inline directives](docs/usage.md#working-across-charts)
- [Why chartfmt skips Redis PodMonitor and partially formats MySQL Exporter](docs/safety.md)
- [Development, tests and benchmarks](docs/development.md)
