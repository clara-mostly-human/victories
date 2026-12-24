# then.sh PATTERN COMMAND...: runs COMMAND once no program with PATTERN in its line is left; takes games/stop away first
cd /Users/me/Projects/victris/split/join/games
p=$1; shift
while pgrep -f "$p" > /dev/null; do sleep 2; done
mv stop stop.$(date +%H%M%S)
exec $@
