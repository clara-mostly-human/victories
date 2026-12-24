# anew.sh NAME AGAINST BOOKS: on every turn the solver changed in a series, what BOOKS play there anew, graded exactly against the turn sent
cd /Users/me/Projects/victris/split/join/games
export VICTRIS_STORE_BITS=21
grep -h "^CHANGED" out/$1-*.txt | sed 's/^CHANGED //' > an-$1.list
mv an-$1.jsonl an-$1.old.jsonl 2>/dev/null
nice -n 5 ./hiddenworth15 $3 an-$1.jsonl $(ls rep/$1/*.jsonl) --against $2 --at an-$1.list --unseen ${4:-0}
nice -n 10 ./guided-j v11.json an-$1.jsonl an-$1.graded.jsonl --grade 6
for b in 0 1 2; do grep "\"book\":$b" an-$1.graded.jsonl > an-$1.$b.jsonl; [[ -s an-$1.$b.jsonl ]] && { echo "= book $b of $3 against the turn sent"; python3 -I grade.py an-$1.$b.jsonl; }; done
