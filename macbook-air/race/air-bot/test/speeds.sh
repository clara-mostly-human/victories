cd ~/Projects/victris/race/air-bot
for r in 1 2 3; do
python3 test/speed.py 2M 2000000 2k1w2048n1024c31 8
python3 test/speed.py 800k 800000 2k1w2048n512c31 8
done
echo END
