#!/usr/bin/env bash
set -euo pipefail
version=$(cargo metadata --locked --no-deps --format-version 1 | node -p "JSON.parse(require('fs').readFileSync(0, 'utf8')).packages[0].version")
if [[ "$GITHUB_REF_TYPE" == tag && "$GITHUB_REF_NAME" != "v$version" ]]; then
  echo "::error file=Cargo.toml::Release tag $GITHUB_REF_NAME does not match Cargo version $version"
  exit 1
fi
if ! awk '/^  version:/ {found=1; next} /^  [^ ]/ {found=0} found && $1=="default:" {print $2}' action.yml | tr -d '\r' | grep -Fx "v$version"; then
  echo "::error file=action.yml::Set the binary version default to v$version"
  exit 1
fi
if [[ $(node -p 'require("./vscode/package.json").version') != "$version" ]]; then
  echo "::error file=vscode/package.json::Set the extension version to $version"
  exit 1
fi
