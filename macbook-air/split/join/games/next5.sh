cd /Users/me/Projects/victris/split/join/games
while [ ! -e up5.done ]; do sleep 2; done
zsh think5.sh arena-t 530 140 th
date > th.done
MAPS="columns-21 pillars-21" THREADS=2 zsh two5.sh arena-t 531 546 L3:st18t:st18
