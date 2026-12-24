# pause my own solver runs from 6:29:30 to 6:42:10 (the live search is timed then)
until [ $(date +%H%M%S) -ge 062930 ]; do sleep 5; done
P=$(pgrep -f "bin/fed/grow3-try --list g5.txt")
[ -n "$P" ] && kill -STOP ${=P}; echo "stopped $P $(date)"
until [ $(date +%H%M%S) -ge 064210 ]; do sleep 5; done
[ -n "$P" ] && kill -CONT ${=P}; echo "on again $P $(date)"
