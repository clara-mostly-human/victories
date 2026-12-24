# waits for the running series and the new program; then two games at once: pads form (its count goes on), hidden form with the known reloads against v12
cd /Users/me/Projects/victris/split/join/games
while pgrep -f "two3.sh arena-g" > /dev/null || [[ ! -x arena-h ]]; do sleep 2; done
sleep 2
mv stop stop.$(date +%H%M%S)
zsh two3.sh arena-h 312 340 h3:v12:hid8k e3:own8p:v11 > two9.log 2>&1
