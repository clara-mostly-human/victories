# grade.sh NAME: what each changed turn of a series gave up exactly at the true position, before and after the change
cd /Users/me/Projects/victris/split/join/games
grep -h "^CHANGED" out/$1-*.txt | sed 's/^CHANGED //' > ch-$1.jsonl
VICTRIS_STORE_BITS=21 nice -n 10 ./guided-i v11.json ch-$1.jsonl gr-$1.jsonl --grade ${2:-6}
python3 -I grade.py gr-$1.jsonl
