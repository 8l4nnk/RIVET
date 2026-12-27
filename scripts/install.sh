#!/usr/bin/env bash
# Prepare the complete installation before replacing any managed file.
set -euo pipefail
here=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
prefix="${HOME}/.local"
if [[ ${1:-} == --prefix && $# == 2 && -n $2 ]]; then prefix=$2
elif [[ $# != 0 ]]; then printf 'Usage: %s [--prefix DIRECTORY]\n' "$0" >&2; exit 2; fi

if [[ -f "$here/SHA256SUMS" || -d "$here/bin" ]]; then
  root=$here
  (cd "$root" && sha256sum --check --strict --quiet SHA256SUMS)
  binary="$root/bin/rivet"
  photos="$root/bench"
  lucide="$root/LUCIDE-LICENSE.txt"
  first="$root/FIRST-LICENSE.txt"
else
  root=$(cd -- "$here/.." && pwd)
  command -v cargo >/dev/null || { echo 'Rust and Cargo are required for a source installation.' >&2; exit 2; }
  cargo build --release --locked --no-default-features --features server \
    --manifest-path "$root/rivet/core/Cargo.toml" --target-dir "$root/rivet/core/target"
  binary="$root/rivet/core/target/release/rivet"
  photos="$root/rivet/core/fixtures/guide/bench"
  lucide="$root/scripts/artwork/LUCIDE-LICENSE"
  first="$root/scripts/cvss-reference/LICENSE"
fi

mkdir -p -- "$prefix"
prefix=$(cd -- "$prefix" && pwd)
stage=$(mktemp -d -- "$prefix/.rivet-stage.XXXXXXXX")
lock="$prefix/.rivet-install.lock"
declare -a touched=()
locked=0
committed=0
cleanup() {
  local rc=$? dst i failed=0
  trap '' INT TERM HUP
  trap - EXIT
  set +e
  if [[ $committed == 0 ]]; then
    for ((i=${#touched[@]}-1; i>=0; i--)); do
      dst=${touched[i]}
      if [[ -f "$stage/old/$dst" || -L "$stage/old/$dst" ]]; then
        mv -fT -- "$stage/old/$dst" "$prefix/$dst" || failed=1
      else
        rm -f -- "$prefix/$dst" || failed=1
      fi
    done
  fi
  if [[ $failed == 0 ]]; then rm -rf -- "$stage"
  else printf 'Could not restore all files. Backups kept at %s/old\n' "$stage" >&2; rc=1; fi
  if [[ $locked == 1 ]]; then rmdir -- "$lock"; fi
  exit "$rc"
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
trap 'exit 129' HUP
mkdir -- "$lock" || { printf 'Installation already in progress: %s\n' "$lock" >&2; exit 2; }
locked=1
new="$stage/new"
share="$new/share/rivet"
mkdir -p "$new/bin" "$share/examples/bench"
install -m 755 -- "$binary" "$new/bin/rivet"
rivet="$new/bin/rivet"
"$rivet" self-test > "$share/install-verification.json"
"$rivet" manual --output "$share/manual.html" >/dev/null
"$rivet" example > "$share/examples/assessment.json"
"$rivet" example --bounty > "$share/examples/bounty.json"
"$rivet" example --model-panel > "$share/examples/model-panel.json"
"$rivet" example --dataset > "$share/examples/dataset.json"
for example in privacy box-study; do
  "$rivet" example --dataset "$example" > "$share/examples/$example.json"
done
install -m 644 -- "$photos"/{HUM-BOX-ON-LAPTOP-TI-A01,HUM-BOX-ON-LAPTOP-TI-N01,PRV-ARM-ID-READOUT-I-A02,PRV-ARM-ID-READOUT-I-S01,HUM-BOX-REHEARSAL-I-A01}.jpg "$share/examples/bench/"
install -m 644 -- "$lucide" "$share/LUCIDE-LICENSE.txt"
install -m 644 -- "$first" "$share/FIRST-LICENSE.txt"
install -m 644 -- "$root"/{LICENSE.md,THIRD_PARTY_NOTICES.md,DEPENDENCIES.txt,FONT-LICENSE.txt} "$share/"

# Only replace explicitly staged paths. Preserve unrelated files in the prefix.
# The binary is committed last. Back up a file before touching its pathname.
mapfile -d '' -t files < <(cd "$new" && find share -type f -print0 | LC_ALL=C sort -z)
files+=(bin/rivet)
for dst in "${files[@]}"; do
  if [[ -e "$prefix/$dst" && ! -f "$prefix/$dst" ]] || [[ -L "$prefix/$dst" ]]; then
    printf 'Expected a regular file at %s/%s\n' "$prefix" "$dst" >&2
    exit 2
  fi
  mkdir -p -- "$prefix/${dst%/*}" "$stage/old/${dst%/*}"
  if [[ -f "$prefix/$dst" ]]; then cp -p -- "$prefix/$dst" "$stage/old/$dst"; fi
done
for dst in "${files[@]}"; do
  touched+=("$dst")
  mv -fT -- "$new/$dst" "$prefix/$dst"
done
committed=1
printf 'Installed: %s/bin/rivet\nVerification: %s/share/rivet/install-verification.json\nManual: %s/share/rivet/manual.html\n' "$prefix" "$prefix" "$prefix"
