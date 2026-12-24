# hm-stop.sh: one piece of the recording with the mini's lines is enough; ends hs4.sh and its recorder after it
cd /Users/me/Projects/victris/split/join/games
while [[ ! -e hm-1.jsonl ]]; do sleep 1; done
pkill -f "zsh hs4.sh"; pkill -f "hiddenset-c record live12s.json hm-2.part"
date > hm-stopped
