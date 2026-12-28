#!/usr/bin/env bash
set -euo pipefail

NIGHTLY_BIN_DIR="$(dirname "$(rustup which --toolchain nightly-2026-11-16 cargo)")"
export PATH="${NIGHTLY_BIN_DIR}:${PATH}"

cd "$(dirname "$0")/kernel"
if [ "$#" -eq 0 ]; then
  exec cargo osdk run
else
  exec cargo osdk "$@"
fi
