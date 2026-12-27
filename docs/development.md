# Developing chartfmt

## Development and testing

Run from the project root using Cargo, Git and Helm. Set HELM to an executable path if needed.

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo test --locked --test helm -- --ignored
cargo build --release --locked
cargo run --locked --release --example benchmark
cargo run --locked --release --example benchmark -- --extended
cargo test --locked --test real -- --ignored
```

The [benchmark runner](../examples/benchmark.rs) downloads [pinned chart revisions](../bench/charts.json) into target/bench and writes results.json there. Run it again with `--extended` to add [18 more charts](../bench/extended.json) from the same pinned repositories and write extended-results.json. The real-chart test suite needs both runs. Add `-- --offline` to reuse them or `-- --cache DIR` to change the cache. The corpus tests use the default cache. The runner uses explicit default settings so local config files cannot skew results. The PowerShell wrapper still accepts `-Offline`, `-Cache` and `-Extended`. Time includes CLI startup and JSON decoding. Run the benchmark again after changing the release build.

The corpus test requires full support for at least 681 of the original 693 files, 544 of the additional 581 files and all 54 original templates. It compares the CLI and library classifications and checks changed values.yaml files by rendering a digest of the values loaded by Helm. The Helm tests compare parsed manifests across alternate values. The corpus test isolates changed YAML templates with their upstream helpers and values, synthetic chart metadata and two configurations per template. It normalizes Podinfo's random five-character test name suffix. This checks the affected templates independently of unrelated dependencies and hooks. A separate Helm test renders the first named definition in each of the 16 supported helper files with two value sets and compares base64-encoded output so whitespace differences remain visible. Tests also introduce a spacing edit in isolated kube-state-metrics, cert-manager, External Secrets and Grafana templates. They compare parsed Helm renders with different values and exercise a Tempo ServiceMonitor with its helper definitions. The GitHub Actions workflow includes these checks.

## Whole-chart regressions

These checks are separate from the 693-file corpus. Use fresh directories under target/ for these pinned checkouts.

```sh
git clone https://github.com/goharbor/harbor-helm.git target/harbor
git -C target/harbor checkout --detach 9f4c8d33cb5dc53459d60de6f6f14d2606a93fc9
git clone https://github.com/kedacore/charts.git target/keda
git -C target/keda checkout --detach ba591aed2e891a2ee107b1761ce36077149ae711
cargo test --locked --test upstream -- --ignored
```

Harbor improved from 36 full, 19 partial and one skipped file in 0.16.4 to 53 full, three partial and zero skipped files in both 1.0.0 and 1.1.0. The test renders twice before editing, permits only observed changes in specific generated secrets and checksums, and compares parsed manifests after both YAML-only and whole-chart writes. It tests default values, two-item placement constraints, Jaeger and OpenTelemetry tracing, metrics and alternative exposure settings. The KEDA Cosmos DB chart is checked with and without extra labels. All writes target temporary copies.

## Release builds

The [release workflow](../.github/workflows/release.yml) runs on version tags or manual dispatch. It builds Linux x86-64, Windows x86-64, macOS Intel and Apple Silicon binaries and the VSIX. The Apple Silicon binary is built on `macos-latest` and keeps the macOS 11.0 minimum. The Intel binary is built on `macos-15-intel` and keeps the macOS 10.12 minimum. Download its `chartfmt-release` artifact and verify all five files against SHA256SUMS.

1. Update Cargo.toml, Cargo.lock, vscode/package.json, its lockfile, the Action default, examples and changelog together.
2. Run the checks above. Run `npm ci --prefix vscode --ignore-scripts` followed by `npm run package --prefix vscode`. CI tests the extension in VS Code on Linux.
3. After checks pass, tag the reviewed commit. Use a new version for corrections to published releases.
4. Prepare a GitHub release under the maintainer account. Attach the four binaries, VSIX and SHA256SUMS. Confirm the uploaded checksums and native version before publishing.
5. Publishing a stable GitHub release triggers the [GHCR workflow](../.github/workflows/image.yml). Verify anonymous pulls, apply the generated `chartfmt-homebrew` formula from the same run (or run `node .github/scripts/update-homebrew.cjs dist/SHA256SUMS` locally) and test the Action's default binary. The Cargo and npm registries have separate release processes.

## Benchmark

The original three-chart trial contains 93 YAML files from Podinfo, Alertmanager and Prometheus Blackbox Exporter. The eight-chart set adds Grafana, Argo CD, cert-manager, ingress-nginx and External Secrets. The twelve-chart run adds Prometheus Node Exporter, kube-state-metrics, Prometheus Adapter and Prometheus Pushgateway. The extended run adds eighteen Prometheus, Grafana and Argo charts.

| v1.1.1 corpus | Full | Partial | Skipped | Markdown excluded | Total |
|---|---:|---:|---:|---:|---:|
| Original templates | 54 | 0 | 0 | 0 | 54 |
| Original other YAML | 39 | 0 | 0 | 0 | 39 |
| Eight charts | 544 | 3 | 4 | 4 | 555 |
| Twelve charts, templates | 400 | 2 | 4 | 0 | 406 |
| Twelve charts, other YAML | 265 | 0 | 1 | 0 | 266 |
| Twelve charts, helpers | 16 | 1 | 0 | 4 | 21 |
| **Twelve charts, total** | **681** | **3** | **5** | **4** | **693** |
| Thirty charts, templates | 682 | 18 | 20 | 0 | 720 |
| Thirty charts, other YAML | 497 | 0 | 1 | 0 | 498 |
| Thirty charts, helpers | 46 | 2 | 0 | 8 | 56 |
| **Thirty charts, total** | **1,225** | **20** | **21** | **8** | **1,274** |

The v1.0.0 benchmark checked 675 of 693 files as standalone inputs. In v1.1.0 the same standalone invocation fully checks 677. Chart-directory mode resolves four more files using local definitions, bringing the count to 681 out of 693 files (98.3%), or 681 out of 689 eligible files (98.8%). The full thirty-chart run checks 1,183 standalone inputs and 1,225 with chart context in v1.1.1 (96.2% of the corpus).

The runner stores both `standalone_status` and the chart-aware `status` in JSON. The latter uses the chart directory result for templates and individual files elsewhere. Timings cover standalone CLI batches only. Full counts include clean files and files with verified edits. Partial and excluded files never count as full. The helper category includes .tpl and .gotmpl files. Other YAML includes chart metadata, values, CI examples and test cases. These figures measure formatter coverage, not the proportion of charts that render for every set of values.

### Cache performance

After building the release binary and running the extended benchmark, run `node bench/cache.cjs` with Node 22. Each of three trials checks the thirty chart directories with an empty chartfmt cache and repeats the check using the same cache. The script compares JSON reports and prints median wall times. On one Windows development machine the medians were 1,495 ms cold and 206 ms warm. These measurements include process startup and filesystem access. The OS file cache remains enabled.
