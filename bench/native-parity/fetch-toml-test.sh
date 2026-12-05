#!/bin/sh
# Fetches the official toml-test suites (pinned) into target/toml-test for the
# `toml` parity suite. The files are only read as data by the harness.
set -eu
cd "$(dirname "$0")"
dir=target/toml-test
commit=ce08da1ddb075d1c7596d663c7fcba9a2ae02c5c # tag v2.2.0
if [ ! -d "$dir" ]; then
  mkdir -p target
  git clone --quiet --depth 1 --branch v2.2.0 https://github.com/toml-lang/toml-test "$dir"
fi
actual=$(git -C "$dir" rev-parse HEAD)
if [ "$actual" != "$commit" ]; then
  echo "toml-test at $actual, expected $commit; delete $dir and rerun" >&2
  exit 1
fi
echo "toml-test v2.2.0 ready in $dir"
