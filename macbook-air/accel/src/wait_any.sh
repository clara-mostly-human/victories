#!/bin/zsh
# wait_any.sh PATTERN FILES...: until one of the files has the pattern
p=$1; shift; while ! grep -lq -- "$p" "$@" 2>/dev/null; do sleep 2; done; grep -h -- "$p" "$@"; date +%T
