# waits for the running series and the new program, then goes on: hid8 as before (its count goes on), the pads form from zero
cd /Users/me/Projects/victris/split/join/games
while pgrep -f "two3.sh arena-f" > /dev/null || [[ ! -x arena-g ]]; do sleep 2; done
sleep 2
mv stop stop.$(date +%H%M%S)
zsh two3.sh arena-g 312 330 i2:v11:hid8 e3:own8p:v11 > two7.log 2>&1 &
THREADS=1 zsh two3.sh arena-g 331 350 e3:own8p:v11 i2:v11:hid8 > two8.log 2>&1 &
wait
