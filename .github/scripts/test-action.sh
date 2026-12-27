#!/usr/bin/env bash
# Exercise the composite action without network access or registry credentials.
set -euo pipefail
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
export PATH="$work:$PATH" RUNNER_OS=Linux RUNNER_ARCH=X64 CHARTFMT_VERSION=v1.0.0
export CHARTFMT_PATH='charts/my app' CHARTFMT_YAML_ONLY=true CHARTFMT_CHANGED_SINCE='origin/main'
cat > "$work/gh" <<'MOCK'
#!/usr/bin/env bash
set -euo pipefail
[[ $1 == release && $2 == download && $3 == v1.0.0 ]]
echo '#!/usr/bin/env bash' > chartfmt-linux-x86_64
echo 'printf "<%s>\n" "$@"' >> chartfmt-linux-x86_64
sha256sum chartfmt-linux-x86_64 > SHA256SUMS
if [[ -n ${CORRUPT:-} ]]; then echo '# tampered' >> chartfmt-linux-x86_64; fi
MOCK
chmod +x "$work/gh"
run() { bash .github/scripts/check-release.sh; }
[[ $(run) == $'<--check>\n<--yaml-only>\n<--changed-since>\n<origin/main>\n<-->\n<charts/my app>' ]]
unset CHARTFMT_CHANGED_SINCE CHARTFMT_YAML_ONLY
[[ $(run) == $'<--check>\n<-->\n<charts/my app>' ]]
export CHARTFMT_RECURSIVE=true CHARTFMT_ANNOTATIONS=true
[[ $(run) == $'<--check>\n<--recursive>\n<--github>\n<-->\n<charts/my app>' ]]
export CHARTFMT_CONFIG='charts/settings.toml'
[[ $(run) == $'<--check>\n<--recursive>\n<--github>\n<--config>\n<charts/settings.toml>\n<-->\n<charts/my app>' ]]
export CORRUPT=1
if run 2>"$work/error"; then exit 1; fi
grep -q 'Checksum mismatch' "$work/error"
