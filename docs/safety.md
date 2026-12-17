# How chartfmt handles uncertain templates

A **skipped** file stays untouched. A **partial** file can receive verified edits while uncertain regions stay intact. Both produce exit code 2 with `--check` or `--write`.

## Harbor and Alertmanager

In Harbor, a topology spread constraint can start with `- {{ . | toYaml | indent 8 | trim }}` and continue with a sibling `labelSelector:`. chartfmt checks the expected mapping column and merges equivalent YAML stack states across branches. It preserves actions and embedded ConfigMap scalar contents. In chart mode it can also inspect local guarded mapping definitions before accepting a left-trimmed `template` call. A standalone file can remain partial when these definitions are unavailable.

Three Harbor files remain partial. The helper file contains literal text between definitions. The nginx and Redis services use `ipFamilies: {{ toYaml .Values.ipFamily.families }}`. A nonempty array can render as `ipFamilies: - IPv4`, which Helm rejects. When editing the chart manually, place the list on its own lines, for example `ipFamilies: {{- toYaml .Values.ipFamily.families | nindent 4 }}` for a key at column two. Render with both empty and populated values before accepting a fix.

For Alertmanager, the parent affinity key is guarded by an `or` of two settings. Each child requires one of those settings. chartfmt now checks that implication before grouping the conditions. If it cannot establish the relationship it keeps the branches independent. Large templates retain a 2,048-path limit for direct enumeration and separate limits on structural states, work and depth.

## Redis PodMonitor · skipped

In Redis PodMonitor, `{{- with .Values.metrics.podMonitor.sampleLimit -}}` removes whitespace on both sides. When the limit is set, the next YAML key can join the previous line. The same applies to `targetLimit`. chartfmt skips this unsafe edit. In a disposable copy, try retaining the newline after each opening action, for example

```yaml
  {{- with .Values.metrics.podMonitor.sampleLimit }}
  sampleLimit: {{ . }}
  {{- end }}
```

Check with both limits unset, each alone and both together. For example, run `helm template demo ./redis --set metrics.enabled=true,metrics.podMonitor.enabled=true,metrics.podMonitor.sampleLimit=10,metrics.podMonitor.targetLimit=20 --show-only templates/podmonitor.yaml`. Review the rendered YAML before accepting a manual change.

## MySQL Exporter · partial

MySQL Exporter contains literal `*/}}` lines between named definitions. These are outside Go template actions. Helm does not emit underscore-prefixed helpers as manifests. When checking a chart directory, chartfmt preserves that literal text, verifies indentation edits in `_*.tpl` definitions and reports **partial** (exit 2 for check or write). A standalone file or stdin lacks chart context and still skips these stray markers. Review the surrounding comments before removing any text.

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

## What the local chart can prove

A single template cannot tell whether `{{- include "app.labels" . | indent 4 }}` begins with a newline. In chart mode chartfmt can inspect an unambiguous local definition that starts with a newline and a literal mapping. It can also model optional scalar mappings, validation-only helpers built from guards and `fail`, and a whole document delegated to one local helper. Calls are preserved verbatim. Unknown or duplicate definitions stay unresolved. These checks allow kube-state-metrics to keep its additional labels and optional scrape limits without assuming that every helper behaves the same way.

A right trim can be safe when the next pipeline supplies its own newline through `nindent`. In contrast, `---` followed by `{{- if .Values.enabled -}}` and `apiVersion: v1` can produce `---apiVersion: v1`. The External Secrets service account templates and a cert-manager RBAC template still report that boundary. Test the enabled case and keep a newline on at least one side of the action.

A Grafana dashboard entry can supply inline JSON or a file. chartfmt recognizes the flag tracking whether any entry was emitted. It still reports a partial result at the second source guard because specifying both `json` and `file` for one dashboard can produce invalid YAML. Set just one of those fields for each dashboard. The header can be checked independently, and the dashboard section stays intact.

For explicit `values.yaml` and `values.yml` paths outside templates, actions inside YAML strings and comments are literal data. chartfmt preserves expression lines and compares the original and proposed YAML parser events. Stdin has no filename, so template analysis applies.
