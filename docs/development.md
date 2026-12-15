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
cargo test --locked --test real -- --ignored
```

The [benchmark runner](../examples/benchmark.rs) downloads [pinned chart revisions](../bench/charts.json) into target/bench and writes results.json there. Add `-- --offline` to reuse them or `-- --cache DIR` to change the cache. The corpus tests use the default cache. The runner uses explicit default settings so local config files cannot skew results. The PowerShell wrapper still accepts `-Offline` and `-Cache`. Time includes CLI startup and JSON decoding. Run the benchmark again after changing the release build.

The corpus test requires at least 90% full support on the pinned 693 files. It compares the CLI and library classifications and checks changed values.yaml files by rendering a digest of the values loaded by Helm. The Helm tests compare parsed manifests across alternate values. The corpus test isolates changed YAML templates with their upstream helpers and values, synthetic chart metadata and two configurations per template. It normalizes Podinfo's random five-character test name suffix. This checks the affected templates independently of unrelated dependencies and hooks. A separate Helm test renders the first named definition in each of the 16 supported helper files with two value sets and compares base64-encoded output so whitespace differences remain visible. The GitHub Actions workflow includes these checks.

## Release builds

The [release workflow](../.github/workflows/release.yml) builds Linux x86-64, Windows x86-64 and macOS Intel and Apple Silicon binaries. A manual branch run uploads build artifacts for review. Pushing a version tag matching Cargo.toml creates a draft GitHub release with binaries and SHA-256 checksums. Review the draft before publishing. Publish the crate separately with `cargo publish --locked` after reviewing a dry run.

### Release checklist

1. Update Cargo.toml, Cargo.lock, the Action default, usage examples and changelog together.
2. Run the checks above, the plugin tests and `cargo publish --dry-run --locked`. Confirm `cargo run --locked -- --version` matches the planned tag without its leading v.
3. Push the reviewed commit and tag it after checks pass. Use a fresh tag for corrections to published releases.
4. Verify the four draft binaries against SHA256SUMS and check the native executable version. Publish the verified assets and crate under the maintainer account.
5. Install into an empty directory with `cargo install chartfmt --locked --root DIR`. Check the installed version and test the Action with its default binary.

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
