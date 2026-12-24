cd ~/Projects/victris/race/waiting; N=../trees-build/data/scout-nets/isolation-c220-p200-a70; X=../trees-build/field-marshal/target/release/examples/chain
$X $N turns-list.txt turns/chain-0.jsonl 450 0 2>> turns/err.txt || exit 1
$X $N turns-list.txt turns/chain-400.jsonl 450 400 2>> turns/err.txt || exit 1
echo ALL
