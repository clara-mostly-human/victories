#!/bin/bash
# variants-air.sh OUT_FILE: the author's core-variants (run.sh) on a plain copy of 86bffad8d, with the core's cycles counted too
set -e; case $1 in /*) ;; *) echo "an absolute path, please"; exit 1;; esac
export PATH=$HOME/.cargo/bin:$PATH
S=/private/tmp/claude-502/s/540789133633/scratchpad; V=$S/core-variants; out=$1; nets=$S/kit4/x/gpu-search-kit4
cd $S/at-lean/field-marshal
cp $V/core-counts.rs crates/gpusearch/examples/core.rs
for v in 0 1 2 3 4; do
    cp $V/flow_v$v.h crates/gpusearch/src/flow.h
    cargo build --release --offline -p victris-gpusearch --example core --target-dir $V/target 2> $V/build$v.txt || { tail -20 $V/build$v.txt > $out; exit 1; }
    cp $V/target/release/examples/core $V/core$v
done
{ date; sysctl -n machdep.cpu.brand_string; uptime
  for again in 1 2; do for v in 0 1 2 3 4; do echo "== v$v $(date +%T) load $(sysctl -n vm.loadavg)"; $V/core$v $nets 700; done; done; uptime; date; } > $out 2>&1
