# waits for the running series to end, then starts the ones with the newer program
cd /Users/me/Projects/victris/split/join/games
while pgrep -f "two3.sh arena-e" > /dev/null; do sleep 2; done
mv stop stop.$(date +%H%M%S)
zsh two3.sh arena-f 312 330 i2:v11:hid8 e2:own8p:v11 > two5.log 2>&1 &
THREADS=1 zsh two3.sh arena-f 331 350 e2:own8p:v11 i2:v11:hid8 > two6.log 2>&1 &
wait
