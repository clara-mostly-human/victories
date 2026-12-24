#!/bin/zsh
# hold.sh SCRIPT...: runs it with the Air to itself: the shared timing lock taken and the fill
# frozen; both are always given back.
cd /Users/me/Projects/victris/race
until mkdir /tmp/victris-timing 2>/dev/null; do sleep 0.5; done
back() { ../fill/resume.sh; rmdir /tmp/victris-timing }
trap back EXIT; trap 'exit 1' INT TERM
../fill/pause.sh; sleep 1
"$@"
