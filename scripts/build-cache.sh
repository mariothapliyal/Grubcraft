#!/usr/bin/env bash
# A shared cache of the compiled third-party crates, so a fresh cloud
# container does not build all of them from scratch (several minutes on 4
# cores). It lives in the project's shared folder, one set of files per
# Cargo.lock + Cargo.toml + Rust toolchain, and holds no Grubcraft crates:
# those are always rebuilt from the checkout.
#
# The shared folder refuses files over about 500 MB, so a set is split into
# parts of at most 400 MB: <key>.<set>.part-000, -001, ... and a <key>.done
# marker, written last, that names the set and its part count (each save
# writes a set of its own, so two saving at once can't mix their parts). Restore uses a set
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
# This save's own set of parts.
set_id="$$-$RANDOM"

# Prints the paths of this key's parts, in order, when the marker names a
# complete set, and returns 1 otherwise.
complete_parts() {
  local id n i idx
  [ -f "$marker" ] || return 1
  read -r id n < "$marker" || return 1
  [[ $id =~ ^[0-9]+-[0-9]+$ && $n =~ ^[1-9][0-9]*$ ]] || return 1
  for ((i = 0; i < n; i++)); do
    printf -v idx '%03d' "$i"
    [ -f "${dir:?}/$key.$id.part-$idx" ] || return 1
    echo "$dir/$key.$id.part-$idx"
  done
}

# Deletes what this save wrote, when it fails.
drop_partial() {
  rm -f -- "${dir:?}/$key.$set_id".part-* "${dir:?}/$key.done.tmp.$set_id" 2>/dev/null || true
  if [ -n "$tmp" ]; then
    rm -f -- "$tmp"
  fi
}

fail() {
  echo "build cache: save FAILED for $key: $*" >&2
  drop_partial
  exit 1
}

# Removes what failed saves left in the shared folder more than a day ago:
# this key's parts of sets the marker doesn't name, stray markers, and the
# broken files of the old single-file save (<key>.tar.gz.part.<pid>). Other
# keys' caches stay, for other branches.
prune_cache() {
  local id f
  read -r id _ < "$marker" || return 1
  find "${dir:?}" -maxdepth 1 -type f -mmin +1440 \
    \( -name "$key.*.part-*" -o -name '*.done.tmp.*' -o -name '*.tar.gz.part.*' \) -print |
    while read -r f; do
      [[ $f == "$dir/$key.$id.part-"* ]] || rm -f -- "$f"
    done
}

case "${1:-}" in
  restore)
    if [ -d target/debug/deps ] || [ -d target/release/deps ]; then
      exit 0
    fi
    if listed=$(complete_parts); then
      mapfile -t parts <<< "$listed"
      echo "build cache: unpacking $key (${#parts[@]} parts)"
      mkdir -p target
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
    # Write this save's own set. Restore cannot see it until the marker
    # naming it is written, last.
    prefix="$dir/$key.$set_id.part-"
    echo "build cache: writing $key in parts of $chunk"
    split -b "$chunk" -d -a 3 "$tmp" "$prefix" || fail "could not write the parts to $dir"
    # The shared folder has cut files short without an error before: check
    # the parts hold every byte.
    parts=("$prefix"???)
    count=${#parts[@]}
    total=$(stat -c %s -- "${parts[@]}" | awk '{t += $1} END {print t + 0}') || fail "cannot read the parts"
    if [ "$total" -ne "$size" ]; then
      fail "the parts hold $total bytes, expected $size"
    fi
    printf '%s %s\n' "$set_id" "$count" > "$dir/$key.done.tmp.$set_id" || fail "could not write the marker"
    mv -- "$dir/$key.done.tmp.$set_id" "$marker" || fail "could not write the marker"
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
