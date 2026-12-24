# the turns of the lost games: today's search first, then the one whose lines wait; goes on where it was ended
cd ~/Projects/victris/race/waiting; N=../trees-build/data/scout-nets/isolation-c220-p200-a70; mkdir -p turns
T=../trees-build/field-marshal/target/release/examples/turns; W=slow-waiting/field-marshal/target/release/examples/turns
TURNS_TABLE=1 $T $N turns-new.txt turns/today.jsonl 450 300 >> turns/today-table.txt 2>> turns/err.txt || exit 1
$T $N turns-list.txt turns/today.jsonl 450 300 2>> turns/err.txt || exit 1
TURNS_TABLE=1 $W $N turns-new.txt turns/waiting.jsonl 450 300 >> turns/waiting-table.txt 2>> turns/err.txt || exit 1
$W $N turns-list.txt turns/waiting.jsonl 450 300 2>> turns/err.txt || exit 1
echo ALL
