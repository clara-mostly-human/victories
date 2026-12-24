cd ~/Projects/victris/race/waiting; N=../trees-build/data/scout-nets/isolation-c220-p200-a70
../trees-build/field-marshal/target/release/examples/mixways $N turns-list.txt turns/mixways.txt 418 300 2>> turns/err.txt && echo ALL
