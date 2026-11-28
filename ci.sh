#!/usr/bin/env bash
set -euo pipefail

clone_args=(--depth 1)
if [[ -n "${BRANCH:-}" ]]; then
  clone_args+=(--branch "$BRANCH")
fi
git clone "${clone_args[@]}" http://git.friedmicro-lab.org/Homelab_Infra_Public/ironcalc-dump.git src
cd src
cargo build --release
cp target/release/ironcalc-dump /ironcalc-dump
cd ..
/tools/garage-upload.sh ironcalcdump service /ironcalc-dump >/dev/null
./docker.sh ironcalcdump service "${BRANCH:-}" "${NAMESPACE:-}"
