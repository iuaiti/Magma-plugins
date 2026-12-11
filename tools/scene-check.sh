#!/usr/bin/env bash
set -euo pipefail

scene=${1:?usage: scene-check.sh <scene in tools/bench-scenes> [ticks]}
ticks=${2:-2000}
source "$(dirname "$0")/bench-common.sh"
file=$root/tools/bench-scenes/$scene.txt
[[ -f $file ]] || { echo "no scene $file" >&2; exit 2; }
grep -q '^check ' "$file" || { echo "scene $scene has no check lines" >&2; exit 2; }

run_side() {
  local side
  local label
  local start
  side=$1
  label=${2:-$1}
  dir=$scratch/$label
  mkdir -p "$dir"
  write_config "$dir" "server-port=$(free_port)"
  start_server "$side" "$dir" server console
  wait_for "$dir/log" 'Done (' 180 "$server"
  echo "gamerule spawn_mobs false" >&"$console"
  echo "tick freeze" >&"$console"
  send_scene "$file"
  echo "say scene built" >&"$console"
  wait_for "$dir/log" 'scene built' 600 "$server"
  sleep "${BENCH_SETTLE:-10}"
  local recorder=
  if [[ -n ${SCENE_PERF:-} && $label == ours ]]; then
    perf record ${SCENE_PERF_ARGS:--F 999 -g} -p "$server" -o "$SCENE_PERF" > /dev/null 2>&1 &
    recorder=$!
  fi
  echo "tick sprint $ticks" >&"$console"
  wait_for "$dir/log" 'Sprint completed' 1800 "$server"
  if [[ -n $recorder ]]; then
    kill -INT "$recorder"
    wait "$recorder" || true
  fi
  start=$(wc -l < "$dir/log")
  sed -n 's/^check //p' "$file" >&"$console"
  echo "say checks done" >&"$console"
  wait_for "$dir/log" 'checks done' 120 "$server"
  echo "stop" >&"$console"
  exec {console}>&-
  wait "$server" || true
  grep -o 'Sprint completed.*' "$dir/log" | sed "s/^/$label: /"
  tail -n +"$((start + 1))" "$dir/log" | sed 's/^\[[^]]*\] \[[^]]*\]: //' | sed '/checks done/,$d' | python3 "$root/tools/snbt-canonical.py" > "$scratch/$label.checks"
  cp "$scratch/$label.checks" "/tmp/scene-check-$scene-$label.txt"
}

run_side "${SCENE_RIVAL:-fabric-lithium}" rival
if [[ -n ${SCENE_BEFORE:-} ]]; then
  BENCH_BIN=$SCENE_BEFORE run_side ours before
fi
run_side ours
if diff "$scratch/rival.checks" "$scratch/ours.checks" > "$scratch/diff"; then
  echo "state: $(wc -l < "$scratch/rival.checks") check lines match"
else
  echo "state: MISMATCH"
  cat "$scratch/diff"
  exit 1
fi
