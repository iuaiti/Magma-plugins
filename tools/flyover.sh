#!/usr/bin/env bash
set -euo pipefail

out=${1:?usage: [FLYOVER_SPEED=30] [FLYOVER_SECONDS=60] flyover.sh <output folder> <side>... where a side is ours, vanilla or a folder in .rivals}
shift
speed=${FLYOVER_SPEED:-30}
seconds=${FLYOVER_SECONDS:-60}
settle=${FLYOVER_SETTLE:-10}
altitude=${FLYOVER_ALTITUDE:-200}
source "$(dirname "$0")/bench-common.sh"
flyer=$root/target/release/flyover
mkdir -p "$out"

for side in "$@"; do
  dir=$(mktemp -d)
  port=$(free_port)
  write_config "$dir" "server-port=$port" level-type=minecraft:normal "level-seed=${FLYOVER_SEED:-8675309}" generate-structures=true gamemode=creative white-list=false view-distance=16 simulation-distance=10
  if [[ -n ${FLYOVER_PERFORMANCE:-} ]]; then
    printf '%s
' "$FLYOVER_PERFORMANCE" > "$dir/calcite.toml"
  fi
  start_server "$side" "$dir" server console
  wait_for "$dir/log" 'Done (' 300 "$server"
  sleep 5
  cpu_before=$(cpu_ticks "$server")
  "$flyer" "127.0.0.1:$port" "$speed" "$altitude" "$settle" "$seconds" "$out/$side.flight"
  cpu_after=$(cpu_ticks "$server")
  peak=$(awk '/VmHWM/ { printf "%.0f", $2 / 1024 }' "/proc/$server/status")
  echo "stop" >&"$console"
  exec {console}>&-
  wait "$server" || true
  awk -v cpu=$((cpu_after - cpu_before)) -v hz="$(getconf CLK_TCK)" -v wall=$((settle + seconds)) -v peak="$peak" -v side="$side" 'BEGIN { printf "%s\t%.0f%% of a core\t%s MiB peak\n", side, 100 * cpu / hz / wall, peak }' | tee "$out/$side.resources"
  cp "$dir/log" "$out/$side.log"
  rm -rf "$dir"
done
