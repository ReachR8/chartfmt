#!/usr/bin/env bash
set -euo pipefail
version=$(awk -F'"' '/^version = / { print $2; exit }' Cargo.toml)
[[ $(docker run --rm chartfmt --version) == "chartfmt $version" ]]
[[ $(printf 'kind:    Pod\n' | docker run --rm -i chartfmt -) == "kind: Pod" ]]
rc=0
docker run --rm -v "$PWD/tests/chart:/work:ro" chartfmt --check . || rc=$?
[[ $rc == 1 ]]
