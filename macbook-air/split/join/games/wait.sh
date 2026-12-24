# wait.sh MINUTES GAMES PREFIX: until that many games of the series are there or the time is up
cd /Users/me/Projects/victris/split/join/games
for i in {1..$(( $1 * 6 ))}; do sleep 10; [[ $(cat out/$3-*.txt | grep -c GAME) -ge $2 ]] && break; done
python3 -I rw.py rx1.jsonl rx2.jsonl; python3 -I table.py out/$3-*.txt out/$3-*.err; date
