# theirs: is a GPU program of "Use the Air's whole chip" running (by the program's own name, not by what a shell's text contains), or its marker up
theirs() {
  [[ -e /Users/me/Projects/victris/race/gpu-long-run ]] && return 0
  ps -Ao comm= | sed 's|.*/||' | grep -qxE "$(cat /Users/me/Projects/victris/split/join/games/theirs.names)"
}
