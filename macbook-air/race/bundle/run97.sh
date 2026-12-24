# the 97 turns: bundle with and without the patch, empty tree and carried tree; goes on where it was
cd ~/Projects/victris/race/waiting; N=../trees-build/data/scout-nets/isolation-c220-p200-a70; mkdir -p turns/b
for v in ended plain; do X=../bundle/$v/field-marshal/target/release/examples
TURNS_TABLE=1 $X/turns $N turns-list.txt turns/b/$v.jsonl 450 300 >> turns/b/$v-table.txt 2>> turns/err.txt || exit 1
done
for v in ended plain; do X=../bundle/$v/field-marshal/target/release/examples
$X/chain $N turns-list.txt turns/b/$v-chain.jsonl 450 400 2>> turns/err.txt || exit 1
done
echo ALL
