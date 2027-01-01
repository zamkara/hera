#!/bin/sh
# Installs the newest Hera into ~/.local/bin, or into $HERA_BIN. `HERA_VERSION=v1.2.3` picks another one.
set -eu

fail() { echo "hera: $*" >&2; exit 1; }

main() {
  [ "$(uname -s)" = Linux ] || fail "only Linux is supported"
  case "$(uname -m)" in
    x86_64 | amd64) arch=x86_64 ;;
    aarch64 | arm64) arch=aarch64 ;;
    *) fail "no binary for $(uname -m)" ;;
  esac
  from=https://github.com/zamkara/hera/releases
  if [ -n "${HERA_VERSION:-}" ]; then from=$from/download/$HERA_VERSION; else from=$from/latest/download; fi
  name=hera-$arch-linux.tar.gz
  into=${HERA_BIN:-$HOME/.local/bin}
  temp=$(mktemp -d)
  trap 'rm -rf "$temp"' EXIT
  curl -fsSL "$from/$name" -o "$temp/$name" || fail "could not download $from/$name"
  curl -fsSL "$from/SHA256SUMS" -o "$temp/SHA256SUMS" || fail "could not download the checksums"
  (cd "$temp" && grep " $name\$" SHA256SUMS | sha256sum -c - >/dev/null) || fail "the checksum does not match"
  tar -xzf "$temp/$name" -C "$temp" hera
  mkdir -p "$into"
  install -m 755 "$temp/hera" "$into/hera"
  echo "Installed: $("$into/hera" --version) in $into"
  case ":$PATH:" in *":$into:"*) ;; *) echo "Add $into to your PATH." ;; esac
  echo "Next: hera setup"
}

main
