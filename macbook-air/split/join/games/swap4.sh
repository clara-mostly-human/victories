cd /Users/me/Projects/victris/split/join/games
while pgrep -f "two3.sh arena-i" > /dev/null; do sleep 2; done
sleep 1; mv stop stop.$(date +%H%M%S)
zsh two3.sh arena-j 313 340 h4:v12:hid3k > two13.log 2>&1
