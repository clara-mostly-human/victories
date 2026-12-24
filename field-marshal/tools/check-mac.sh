#!/bin/bash
# The tests that need a real chip, for the Mac a release is built for. GitHub runs all the others (.github/workflows/tests.yml).
#   tools/check-mac.sh NETS [MODELS]
# NETS: the folder with the networks of the release; MODELS: the folder with the Neural Engine's models of the same networks, where the bot uses that.
# It ends with an error when a test fails, or when there was no chip to test on.
set -euo pipefail
export GPUSEARCH_NETS=$(cd "$1" && pwd)
if [ $# -gt 1 ]; then export GPUSEARCH_MODELS=$(cd "$2" && pwd); fi
cd "$(dirname "$0")/.."
log=$(mktemp)
trap 'rm -f "$log"' EXIT
cargo test --release --locked -p victris-gpusearch --lib --test metal --test memory --test pause --test shots --test undone -- --nocapture 2>&1 | tee "$log"
cargo test --release --locked -p victris-forest -- --nocapture
if grep -q "nothing to check on this machine" "$log"; then
    echo "NOT CHECKED: the search did not get a chip on this machine" >&2
    exit 1
fi
echo "all right on this chip"
