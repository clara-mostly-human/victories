#!/bin/bash
# variants-run.sh OUT_FILE(absolute): the timing part of variants-air.sh, with what it built
S=/private/tmp/claude-502/s/540789133633/scratchpad; V=$S/core-variants; nets=$S/kit4/x/gpu-search-kit4
{ date; sysctl -n machdep.cpu.brand_string; uptime
  for again in 1 2; do for v in 0 1 2 3 4; do echo "== v$v $(date +%T) load $(sysctl -n vm.loadavg)"; $V/core$v $nets 700; done; done
  echo "== end $(date +%T) load $(sysctl -n vm.loadavg)"; } > $1 2>&1
grep "==\|cycles a step" $1
