#!/bin/zsh
# window.sh BIN: 75 positions at 5 ticks on a quiet Air: the GPU alone, with CPU solvers beside it, the CPU alone
cd /Users/me/Projects/victris/race; b=$1; t0=$(date +%s)
one() { n=$1; most=$2; shift 2
  echo "== $n $(date +%T) load $(sysctl -n vm.loadavg)"; ./split.sh $n $b "$@" & me=$!
  for i in $(seq 1 $((most*2))); do sleep 0.5; kill -0 $me 2>/dev/null || break; done
  kill -0 $me 2>/dev/null && { echo "stopped after $most s"; pkill -P $me; wait $me; }
  echo "$n done at $(date +%T): $(wc -l < runs/$n.jsonl) of 75" }
one s_gpu 170 --mill-listers 3
one s_b6 130 --mill-listers 3 --beside 6 --beside-qos 25 --beside-budget 15
left=$((585 - $(date +%s) + t0))
export MILLS=0; one s_cpu $((left < 160 ? left : 160)) --threads 10; unset MILLS
left=$((585 - $(date +%s) + t0))
[ $left -gt 60 ] && one s_b9 $left --mill-listers 3 --beside 9 --beside-qos 25 --beside-budget 15
echo "== end $(date +%T)"
