#!/bin/zsh
# The new GPU search with the network of some batches on the Neural Engine. No bot, no token, nothing outside this folder.
#   ./run.sh PART     1 to 7, each 20 to 45 seconds, for the gaps between matches; "all" for one after another
# 1 to 3: batches back to back, no search. 4 to 7: whole searches as the bot runs them, 450 ms a move.
# Every part adds to result.txt here and prints as it goes.
cd "$(dirname "$0")"; setopt NO_BG_NICE
S=0/1/3,1/4/4,0/1/4,1/3/4,1/3/3,0/1/2    # first/of/batches out: of every "of" batches the first "first" go to the Neural Engine; 0/1/3 is the GPU alone as the bot would run it
part() {
  echo "== part $1, $(date +%H:%M:%S), $(sysctl -n machdep.cpu.brand_string), load $(sysctl -n vm.loadavg)"
  case $1 in
    1) ./engine nets models columns-21 tail 0 2 512,256 ;;
    2) ./engine nets models columns-21 whole 0 2 512,256 ;;
    3) ./engine nets models columns-21 tail 1000 2 512,256 ;;
    4) ./beside nets models columns-21 tail $S 6 2 ;;
    5) ./beside nets models columns-21 whole $S 6 2 ;;
    6) ./beside nets models arena-21 tail $S 6 2 ;;
    7) ./beside nets models columns-21 tail $S 6 2 1000 ;;
  esac
  echo "exit $?, $(date +%H:%M:%S)"
}
{ if [ "${1:-all}" = all ]; then for p in 1 2 3 4 5 6 7; do part $p; done; else part $1; fi } 2>&1 | tee -a result.txt
