# chartfmt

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

### Prometheus Node Exporter

**Before**

```yaml
                mountPath: /host/proc
                {{- with .Values.hostProcFsMount.mountPropagation }}
                mountPropagation: {{ . }}
                {{- end }}
                readOnly:  true
```

**After**

```yaml
                mountPath: /host/proc
                {{- with .Values.hostProcFsMount.mountPropagation }}
                mountPropagation: {{ . }}
                {{- end }}
                readOnly: true
```

## Install

```sh
cargo install chartfmt --locked
```

With mise, run `mise use -g github:ReachR8/chartfmt`.

With cargo-binstall, run `cargo binstall chartfmt`.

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
- [Editors](prettier-plugin/README.md)
- [Why chartfmt skips Redis PodMonitor and partially formats MySQL Exporter](docs/safety.md)
- [Development, tests and benchmarks](docs/development.md)
