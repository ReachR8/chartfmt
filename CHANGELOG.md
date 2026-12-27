# Changelog

## 1.2.0

- Load sibling chart helpers in the language server, accept `--flag=value` forms, and treat `--stdin-filepath` as the path for stdin config, exclude and file-type detection.
- Pretty-print `--doctor` settings and exclude globs, restart the VS Code language server when `chartfmt.executablePath` changes, and accept an optional Action `config` input.
- Update GitHub Actions majors, Cargo crates (`toml` 1, `similar` 3, `sha2` 0.11) and VS Code packaging dependencies.
- Build the Apple Silicon release binary on `macos-latest` and keep the Intel binary on `macos-15-intel`, preserving the macOS 11.0 and 10.12 minimums.

## 1.1.2

- Keep checking other files when a watched file is renamed or deleted. Report the missing path and resume checking it automatically when it returns.

## 1.1.1

- Fully check 1,225 of 1,274 files across 30 pinned charts, up from 1,202. Support more quoted includes, guarded ranges and escaped apostrophes in multiline YAML. Treat YAML test data under chart ci/ and tests/ as values.
- Reuse clean cache entries across separate checks and avoid rereading unchanged files on every watch poll.
- Refresh VS Code diagnostics after .chartfmt.toml changes, highlight trailing spaces in colored diffs and improve doctor guidance.
- Cancel superseded checks and generate a Homebrew formula from verified release checksums.

## 1.1.0

- Resolve more chart-local helpers, validation actions and newline boundaries. Recognize conditional dashboard entries and explain overlapping JSON and file sources.
- Preserve standalone `# chartfmt-ignore` and `# chartfmt-off` / `# chartfmt-on` regions. Exclude Markdown templates and handle literal expressions in values files.
- Add `--init`, `--doctor`, `--watch`, `--recursive`, `--jobs`, `--cache` and terminal diff colors. Writes remain opt-in.
- Provide a stdio language server, a VS Code extension with diagnostics, SARIF 2.1.0 and GitHub Actions annotations. Changed files report the first edit line.
- Add a GHCR container, Homebrew installation and examples for GitLab CI and optional formatting pull requests.
- Extend the benchmark to 30 charts. Fully check 681 of the original 693 files in chart mode and 1,202 of 1,274 across the larger set. Report Markdown exclusions separately.

## 1.0.0

- Check complex Helm templates with guarded parent mappings, nested list loops, range fallback branches and trimmed list-item mappings. Preserve literal and folded configuration blocks.
- Resolve a limited set of guarded named templates from local chart helpers. Keep ambiguous calls partial and explain inline `toYaml` collection risks.
- Select files with `--yaml-only`, `--changed`, `--changed-since REF` and config-relative `exclude` globs. The Action accepts `yaml-only` and `changed-since`.
- Report excluded files separately in JSON. The standard preview and exit codes remain unchanged. Consumers of status strings should handle `excluded` when using exclusions.
- Fully check all 93 files in the original trial, 675 of 693 files across twelve pinned charts and 53 of 56 Harbor templates. Test complete Harbor and KEDA renders in CI.
- Git is required only for Git filters. Helm remains optional at runtime. The Prettier 3 plugin continues to use the chartfmt executable on PATH.

## 0.16.4

- Add cargo-binstall metadata for the four release binaries and document installation with mise.
- Add a terminal demo and a direct link to editor setup.

## 0.16.3

- Check the release tag and Action default against Cargo metadata before building binaries.
- Point the Action and installation examples at v0.16.3. Formatter behavior is unchanged.

## 0.16.2

- Updated Action metadata. The GitHub tag pointed to Cargo version 0.16.1, so the release workflow rejected the mismatch and the release shipped without binary assets.

## 0.16.1

- Reorganize the README and move detailed guides into docs.
- Update the Prettier plugin installation instructions.

## 0.16.0

- Warn on incomplete previews, distinguish discovered and processed files, and show bounded action context.
- Expand Helm template coverage and preserve literal text between helpers in chart-discovered underscore-prefixed .tpl files.
- Explain unsafe right trims and add Windows setup, executable selection and line-ending checks.

### Comparing with the previous release

Earlier development builds also reported 0.15.0. For a reproducible comparison with the old release, install it separately. This leaves your PATH unchanged.

```powershell
$old = Join-Path $env:TEMP ("chartfmt-old-" + [guid]::NewGuid())
cargo install chartfmt --version 0.15.0 --locked --root $old
& "$old\bin\chartfmt.exe" --version
```

## 0.15.0

- Process 674 of 693 pinned files fully, with 4 partial and 15 skipped.
- Handle inline with blocks, generated keys, repeated documents, embedded scripts and sidecars. Check simple spacing edits in large templates.
- Report discovered and fully processed counts separately. Distinguish missing inputs from missing templates directories.
- Make --json imply --check and improve trim diagnostics.
- Document first-run checks and reproducible Helm comparisons.

## 0.14.0

- Add an opt-in local Prettier 3 plugin for Helm templates and test it in CI.
- Document VS Code, Zed, Vim and Neovim setup. The plugin requires chartfmt on PATH.
- Update the GitHub Action default binary version to v0.14.0.

## 0.13.0

- Check 669 of 693 pinned files fully, with 9 partial and 15 skipped. Add Helm coverage for conditional keys, generated annotations and image pull secrets.
- Handle additional helper pipelines, right trims, YAML anchors and wrapped single-quoted values. Stream validation for large unchanged templates.

- Find the nearest .chartfmt.toml for each input. Explicit TOML and JSON settings take precedence.
- Add check and write pre-commit hooks, a GitHub Action and a workflow for draft binary releases.
- Run the pinned benchmark with Cargo on Windows, Linux and macOS.
- Add package keywords, categories and a formatting example.

## 0.12.0

- Track YAML collection states across branches in large unchanged templates. Keep the existing projection limits for edits.
- Recognize helper output next to sequence items, dynamic field keys and base64-encoded range values. Preserve commented template examples while formatting surrounding YAML.
- Verify 630 of 693 files fully (90.9%), with 33 partial results and 30 skips. Require at least 90% in the pinned corpus test.
- Compare Helm-loaded values before and after formatting and test generated list entries with empty and populated values.

## 0.11.0

- Preserve dynamic block keys and scalar contents, checking range key bindings and recognizing lower and toRawJson expressions.
- Accept standalone tpl calls in complete document ranges. Runtime YAML remains opaque.
- Compare Helm renders with empty and populated file mappings, string documents and object documents.
- Across twelve charts, 586 files pass fully, 55 partially and 52 are skipped. All eleven newly supported files were already clean.

## 0.10.0

- Recognize `b64enc`, `and` and `or` in scalar expressions, plus split and fromYamlArray in pipelines.
- Allow leading right trims before YAML comments and document markers. Keep rejecting trims that could join adjacent fields.
- Preserve wrapped plain YAML continuation lines and compare parsed values.
- Fully check 575 of 693 files, with 58 partial results and 60 skips. All 11 newly supported files were already clean. One more template now reaches the branch limit after passing the trim check.

## 0.9.0

- Group independent optional mapping fields when a template exceeds the 2,048-path limit. Check both conditional arms for possible continuations before grouping.
- Compare Helm renders for five combinations of optional fields and a helper child.
- Reduce path-limit failures from 36 to 28. Six more files pass fully. The remaining two encounter YAML or indentation checks.
- Across twelve charts, 564 files pass fully, 60 partially and 69 are skipped.

## 0.8.0

- Check trimmed include and indent helpers beneath simple nested keys with empty, inline and multiline output.
- Share validation for single-line conditional arms with identical YAML projections. Keep both actions intact and retain the 2,048-path limit.
- Fully check 558 of 693 files, up from 537. Partial results fell to 65 and skips to 70. The same 36 files still exceed the branch limit.

## 0.7.0

- Count branch combinations before expanding templates and validate unchanged projections once. Keep the 2,048-path limit.
- Recognize additional required, quote and lookup expressions and compact indentation pipelines.
- Add CLI and JSON diagnostic hints and report parser locations for plain YAML errors.
- Expand the pinned benchmark from eight to twelve charts. Full coverage rose from 448 to 450 of the original 555 files and reached 537 of 693 across all twelve.

## 0.6.0

- Added explicit JSON configuration for YAML indentation, helper indentation and partial writes.
- Reindent simple templates using quoted values when every modeled YAML branch remains equivalent.
- Check reachable branch combinations and skip inactive child decisions. Keep expansion limits for large templates.
- Expanded support for version comparisons, typed values, nested pipelines, inline nindent and repeated document ranges.
- Full support reached 448 of 555 files. The expanded trial took about 1.47 seconds on the development machine, up from 0.78 seconds.

## 0.5.0

- Model inline mapping conditions, optional flow-list arguments and repeated map entries while keeping dynamic source lines intact.
- Allow adjacent actions whose whitespace is already removed by the next left trim.
- Resume formatting at independent YAML document boundaries. A partial write can now change later documents and still exit 2.
- Added Helm comparisons for eight conditional combinations and three map sizes. Full coverage reached 394 of 555 files.

## 0.4.0

- Dedicated helper files now indent standalone left-trimmed actions while preserving literal text and action contents.
- Added multiline comments, conditions and variable pipelines, including mergeOverwrite, nested dictionaries and named includes with list arguments.
- Added a diagnostic for unmatched comment terminators between helper definitions.
- Added byte-level helper rendering comparisons and multiline Helm regression tests. Full support increased from 337 to 362 files across the pinned eight-chart corpus.
- The sample chart now returns 1 in check mode because its helper is supported and its YAML needs formatting.

## 0.3.0

- Added action locations, nested block tracking, and checks for unbalanced expressions.
- Expanded support for named templates, dynamic scalar values, variable assignments, comparisons, nested list ranges and multiple expressions.
- Added protected regions. A partial write may change verified root mappings and still exit 2.
- Added unified diffs, verbose diagnostics, JSON check reports and version output.
- Added a pinned eight-chart benchmark and Helm comparisons for changed upstream templates.
- Reached 70 fully supported files in the original 93-file trial. The previous version supported 23.

See the [compatibility matrix](docs/safety.md#compatibility) for remaining limitations.
