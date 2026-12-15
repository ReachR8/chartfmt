# chartfmt

Format Helm charts while preserving Go template expressions and YAML values.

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

## Try it

Preview changes without touching your files. Helm is optional.

```sh
chartfmt ./my-chart --diff
chartfmt ./my-chart --check
```

Apply reviewed changes with `chartfmt ./my-chart --write`. If chartfmt can verify only part of a chart, it can still write safe edits. **Exit code 2 means the run was incomplete or encountered an error.** Review the diff before committing.

## Guides

- [Prebuilt binaries](https://github.com/ReachR8/chartfmt/releases) and [Windows setup](docs/windows.md)
- [CLI usage](docs/usage.md), [configuration](docs/usage.md#configuration) and [CI](docs/usage.md#ci-and-pre-commit)
- [Prettier 3 and editor setup](prettier-plugin/README.md)
- [Why chartfmt skips Redis PodMonitor and partially formats MySQL Exporter](docs/safety.md)
- [Development, tests and benchmarks](docs/development.md)
