#!/usr/bin/env bash

set -euo pipefail

if ! command -v cargo-deny &> /dev/null; then
  echo "cargo-deny is not installed. Install it with 'cargo install --locked cargo-deny' and try again." >&2
  exit 1
fi

cargo deny check
