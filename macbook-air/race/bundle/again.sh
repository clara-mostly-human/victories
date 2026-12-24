# batches, positions a batch and the core's waiting on turns of real games with both programs (speed.sh), then the bundle without the cure a second time over the 97 turns
sh ~/Projects/victris/race/bundle/speed.sh | grep -v ^ALL
cd ~/Projects/victris/race/waiting; N=../trees-build/data/scout-nets/isolation-c220-p200-a70
TURNS_TABLE=1 ../bundle/plain/field-marshal/target/release/examples/turns $N turns-list.txt turns/b/plain2.jsonl 450 300 >> turns/b/plain2-table.txt 2>> turns/err.txt || exit 1
[ $(grep -c . turns/b/plain2.jsonl) = 97 ] && [ $(ls speed/*-[12].txt | wc -l) = 16 ] && echo ALL
