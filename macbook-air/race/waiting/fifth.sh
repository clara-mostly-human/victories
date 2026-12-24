cd ~/Projects/victris/race/waiting; N=../trees-build/data/scout-nets/isolation-c220-p200-a70
TURNS_TABLE=1 ../trees-build/field-marshal/target/release/examples/turns $N turns-fifth.txt turns/today.jsonl 450 300 >> turns/today-table.txt 2>> turns/err.txt || exit 1
TURNS_TABLE=1 slow-waiting/field-marshal/target/release/examples/turns $N turns-fifth.txt turns/waiting.jsonl 450 300 >> turns/waiting-table.txt 2>> turns/err.txt || exit 1
echo ALL
