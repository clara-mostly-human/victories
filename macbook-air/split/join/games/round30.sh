cd /Users/me/Projects/victris/split/join/games
while pgrep -x arena-p > /dev/null || pgrep -f two4.sh > /dev/null; do sleep 1; done
mv stop stop.$(date +%H%M%S)
export GUIDE_ROUND=1
zsh two4.sh arena-p 501 505 L1:live12:live12s >> live30.log 2>&1
