cd ~/Projects/victris/race/waiting; N=../trees-build/data/scout-nets/isolation-c220-p200-a70
../trees-build/field-marshal/target/release/examples/mixat $N turns-list.txt turns/mixat.txt 418 300 2>> turns/err.txt && echo ALL
