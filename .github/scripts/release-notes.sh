#!/bin/bash
# Says which version comes next (into $GITHUB_OUTPUT) and writes what changed since the last one into notes.md.
# A `feat` raises the middle number, everything else the last. A higher version in Cargo.toml wins.
set -euo pipefail

last=$(git tag --list 'v*' --sort=-v:refname | head -n 1)
written=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
range=${last:+$last..}HEAD
subjects=$(git log --no-merges --format='%s (%h)' "$range")

if [ -z "$last" ]; then
  version=$written
else
  IFS=. read -r major minor patch <<<"${last#v}"
  if grep -qE '^feat(\(.*\))?!?:' <<<"$subjects"; then next=$major.$((minor + 1)).0; else next=$major.$minor.$((patch + 1)); fi
  version=$(printf '%s\n%s\n' "$next" "$written" | sort -V | tail -n 1)
fi

section() {
  local found
  found=$(grep -E "^($2)(\(.*\))?!?:" <<<"$subjects" || true)
  [ -z "$found" ] || printf '## %s\n\n%s\n\n' "$1" "$(sed 's/^/- /' <<<"$found")"
}

{
  section "Baru" feat
  section "Perbaikan" fix
  section "Lainnya" 'perf|refactor|docs|chore|test|ci|build'
  other=$(grep -vE '^(feat|fix|perf|refactor|docs|chore|test|ci|build)(\(.*\))?!?:' <<<"$subjects" || true)
  [ -z "$other" ] || printf '## Perubahan lain\n\n%s\n\n' "$(sed 's/^/- /' <<<"$other")"
  printf '## Pasang\n\n```sh\ncurl -fsSL https://raw.githubusercontent.com/zamkara/hera/main/install.sh | sh\nhera setup\n```\n'
} >notes.md

echo "version=$version" >>"$GITHUB_OUTPUT"
