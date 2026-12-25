#!/usr/bin/env bash
set -euo pipefail
[[ $CHARTFMT_VERSION =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "Expected a tag like v1.1.2" >&2; exit 2; }
case "$RUNNER_OS/$RUNNER_ARCH" in
  Linux/X64) asset=chartfmt-linux-x86_64 ;;
  macOS/ARM64) asset=chartfmt-macos-arm64 ;;
  macOS/X64) asset=chartfmt-macos-x86_64 ;;
  Windows/X64) asset=chartfmt-windows-x86_64.exe ;;
  *) echo "Unsupported runner $RUNNER_OS/$RUNNER_ARCH" >&2; exit 2 ;;
esac
tmp=$(mktemp -d)
trap 'rm -f "$tmp/$asset" "$tmp/SHA256SUMS"; rmdir "$tmp"' EXIT
(
  cd "$tmp"
  gh release download "$CHARTFMT_VERSION" --repo ReachR8/chartfmt --pattern "$asset" --pattern SHA256SUMS
  expected=$(awk -v file="$asset" '$2 == file || $2 == ("*" file) {print $1}' SHA256SUMS)
  [[ $expected =~ ^[a-f0-9]{64}$ ]] || { echo "Missing or invalid checksum for $asset" >&2; exit 2; }
  actual=$(openssl dgst -sha256 -r "$asset" | awk '{print $1}')
  [[ $expected == "$actual" ]] || { echo "Checksum mismatch for $asset" >&2; exit 2; }
  chmod +x "$asset"
)
args=(--check)
case "${CHARTFMT_RECURSIVE:-false}" in
  true) args+=(--recursive) ;;
  false) ;;
  *) echo "recursive must be true or false" >&2; exit 2 ;;
esac
case "${CHARTFMT_ANNOTATIONS:-false}" in
  true) args+=(--github) ;;
  false) ;;
  *) echo "annotations must be true or false" >&2; exit 2 ;;
esac
case "${CHARTFMT_YAML_ONLY:-false}" in
  true) args+=(--yaml-only) ;;
  false) ;;
  *) echo "yaml-only must be true or false" >&2; exit 2 ;;
esac
if [[ -n "${CHARTFMT_CHANGED_SINCE:-}" ]]; then
  args+=(--changed-since "$CHARTFMT_CHANGED_SINCE")
fi
if [[ -n "${CHARTFMT_CONFIG:-}" ]]; then
  args+=(--config "$CHARTFMT_CONFIG")
fi
"$tmp/$asset" "${args[@]}" -- "$CHARTFMT_PATH"
