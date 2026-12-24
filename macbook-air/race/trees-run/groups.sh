# waits for the end of the game under way, takes the listener down, times the groups, puts the listener up again
cd ~/Projects/victris/race/air-bot || exit 1
f=$(ls -t logs/foot-soldier/*.jsonl | head -1)
n=$(grep -c '"t":"result"\|"t":"match_end"\|"t":"end"' "$f")
echo "$(date +%H:%M:%S) waiting, $n ends so far"
