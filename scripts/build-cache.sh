#!/usr/bin/env bash
# A shared cache of the compiled third-party crates, so a fresh cloud
# container does not build all of them from scratch (several minutes on 4
# cores). It lives in the project's shared folder, one set of files per
# Cargo.lock + Cargo.toml + Rust toolchain, and holds no Grubcraft crates:
# those are always rebuilt from the checkout.
#
# The shared folder refuses files over about 500 MB, so a set is split into
# parts of at most 400 MB: <key>.tar.gz.part-000, -001, ... and a <key>.done
# marker that holds the part count and is written last. Restore uses a set
# only when the marker and every part are there. A whole <key>.tar.gz file
# from older saves still restores.
#
#   scripts/build-cache.sh restore   unpack the cache into target/ if target/ is empty
#   scripts/build-cache.sh save      pack target/'s third-party crates, if no cache
#                                    for this key exists yet
#
# scripts/pre-pr-check.sh runs both. Without the shared folder (on your own
# machine) it does nothing.
set -euo pipefail
cd "$(dirname "$0")/.."

dir=${GRUBCRAFT_CACHE_DIR:-/mnt/project-files/cache/cargo-target}
chunk=${GRUBCRAFT_CACHE_CHUNK:-400M}
[ -d "$(dirname "$dir")" ] || exit 0

key=$( { cat Cargo.lock Cargo.toml rust-toolchain.toml; rustc -V; uname -m; } | sha256sum | cut -c1-16)
file="$dir/$key.tar.gz"
marker="$dir/$key.done"
tmp=""

# Prints the part count when this key has a complete set of parts, and
# returns 1 otherwise.
complete_parts() {
  local n i idx
  [ -f "$marker" ] || return 1
  read -r n < "$marker" || return 1
  case "$n" in
    ''|*[!0-9]*) return 1 ;;
  esac
  [ "$n" -gt 0 ] || return 1
  for ((i = 0; i < n; i++)); do
    printf -v idx '%03d' "$i"
    [ -f "${dir:?}/$key.tar.gz.part-$idx" ] || return 1
  done
  echo "$n"
}

# Deletes what a failed save left behind for this key. Save only runs when no
# complete set exists, so these files are never a usable cache.
drop_partial() {
  rm -f -- "${dir:?}/$key".tar.gz.part-* "${dir:?}/$key".tmp.* "${dir:?}/$key".done.tmp.* 2>/dev/null || true
  if [ -n "$tmp" ]; then
    rm -f -- "$tmp"
  fi
}

fail() {
  echo "build cache: save FAILED for $key: $*" >&2
  drop_partial
  exit 1
}

# Removes files in the shared folder that nothing needs any more: other keys'
# sets and whole files, leftovers of the old single-file save (<key>.tar.gz.part.<pid>),
# and temp files that a save left more than an hour ago.
prune_cache() {
  local f base
  for f in "${dir:?}"/*; do
    [ -f "$f" ] || continue
    base=${f##*/}
    if [[ $base =~ ^[0-9a-f]{16}\.tar\.gz\.part\.[0-9]+$ ]]; then
      rm -f -- "$f"
    elif [[ $base =~ ^([0-9a-f]{16})\.(done|tar\.gz|tar\.gz\.part-[0-9]{3})$ ]] && [ "${BASH_REMATCH[1]}" != "$key" ]; then
      rm -f -- "$f"
    fi
  done
  find "${dir:?}" -maxdepth 1 -type f -name '*.tmp.*' -mmin +60 -exec rm -f -- {} +
}

case "${1:-}" in
  restore)
    if [ -d target/debug/deps ] || [ -d target/release/deps ]; then
      exit 0
    fi
    if n=$(complete_parts); then
      echo "build cache: unpacking $key ($n parts)"
      mkdir -p target
      parts=()
      for ((i = 0; i < n; i++)); do
        printf -v idx '%03d' "$i"
        parts+=("$dir/$key.tar.gz.part-$idx")
      done
      cat -- "${parts[@]}" | tar -xzf - -C target
    elif [ -f "$file" ]; then
      echo "build cache: unpacking $key"
      mkdir -p target
      tar -xzf "$file" -C target
    else
      if [ -f "$marker" ]; then
        echo "build cache: $key is incomplete, ignoring it"
      fi
      echo "build cache: none for this Cargo.lock yet ($key); building from scratch"
      exit 0
    fi
    ;;
  save)
    if [ -f "$file" ] || complete_parts >/dev/null || [ ! -d target/debug/deps ]; then
      exit 0
    fi
    # The workspace's own packages and targets: left out, they are rebuilt.
    names=$(cargo metadata --no-deps --format-version 1 | python3 -c '
import json, sys
d = json.load(sys.stdin)
names = {p["name"] for p in d["packages"]}
names |= {t["name"] for p in d["packages"] for t in p["targets"]}
print("\n".join(sorted({n.replace("-", "_") for n in names} | names)))')
    excludes=(--exclude='*/incremental' --exclude='*/examples' --exclude='bench' --exclude='stress'
      --exclude='shots' --exclude='balance' --exclude='tmp' --exclude='*.d')
    for n in $names; do
      for sub in deps .fingerprint build; do
        excludes+=(--exclude="*/$sub/$n-*" --exclude="*/$sub/lib$n-*")
      done
      excludes+=(--exclude="debug/$n" --exclude="release/$n" --exclude="debug/$n.*" --exclude="release/$n.*")
    done
    mkdir -p "$dir"
    tmp=$(mktemp -p "${TMPDIR:-/tmp}" build-cache.XXXXXX)
    echo "build cache: packing $key"
    if ! tar -C target -czf "$tmp" "${excludes[@]}" $(cd target && ls -d debug release 2>/dev/null); then
      fail "tar could not pack target/"
    fi
    size=$(stat -c %s "$tmp")
    if [ "$size" -gt $((4 * 1024 * 1024 * 1024)) ]; then
      echo "build cache: $((size / 1048576)) MB is too big, not saved"
      rm -f -- "$tmp"
      exit 0
    fi
    # Write the parts under a temp prefix. Restore cannot see them until they
    # are renamed and the marker is written last.
    prefix="$dir/$key.tmp.$$-"
    echo "build cache: writing $key in parts of $chunk"
    split -b "$chunk" -d -a 3 "$tmp" "$prefix" || fail "could not write the parts to $dir"
    total=0
    count=0
    for ((i = 0; i < 1000; i++)); do
      printf -v idx '%03d' "$i"
      part="$prefix$idx"
      [ -f "$part" ] || break
      part_size=$(stat -c %s "$part") || fail "cannot read $part"
      total=$((total + part_size))
      count=$((count + 1))
    done
    if [ "$count" -lt 1 ] || [ "$total" -ne "$size" ]; then
      fail "the parts hold $total bytes, expected $size"
    fi
    for ((i = 0; i < count; i++)); do
      printf -v idx '%03d' "$i"
      mv -- "$prefix$idx" "$dir/$key.tar.gz.part-$idx" || fail "could not rename part $idx"
    done
    printf '%s\n' "$count" > "$dir/$key.done.tmp.$$" || fail "could not write the marker"
    mv -- "$dir/$key.done.tmp.$$" "$marker" || fail "could not write the marker"
    rm -f -- "$tmp"
    tmp=""
    prune_cache || echo "build cache: could not clean up old files in $dir" >&2
    echo "build cache: saved $((size / 1048576)) MB in $count parts"
    ;;
  *)
    sed -n '2,/^set /{/^set /!p}' "$0"
    exit 2
    ;;
esac
