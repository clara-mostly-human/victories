# mem.sh PROGRAM BOOK: one whole game of the real program against itself on v11's playbook over the ladder's own messages; its memory every 10 s
cd /Users/me/Projects/victris/split/join/games
node ../w2/fleet/duel.mjs --a ../rel/$1 --a-playbooks $2.book.json --b ../rel/$1 --b-playbooks v11.book.json --games 2 --workers 1 --seed 77 --max-load 99 > mem-$2.txt 2> mem-$2.err &
p=$!
while kill -0 $p 2>/dev/null; do ps -Ao rss,pcpu,etime,command | grep "duel-[ab]" | grep -v "grep\|nice" | awk '{print $1/1024" MB", $2"%", $3, $6}' >> mem-$2.log; echo -- >> mem-$2.log; sleep 10; done
