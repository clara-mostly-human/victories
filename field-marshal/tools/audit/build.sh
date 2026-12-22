#!/bin/sh
# Builds the checker (bin/audit) with the solver exactly as it stands in bin/grow3.rs:
# its file is copied, its main left out of the way, and a way in added at the end.
set -e
cd "$(dirname "$0")/../.."
mkdir -p target/audit
# the file's own first comment lines cannot stand inside a module
grep -v '^//!' crates/bot/src/bin/grow3.rs > target/audit/solver.rs
cat crates/bot/src/bin/audit/glue.rs >> target/audit/solver.rs
cargo build --release -p marshal --features audit --bin audit
