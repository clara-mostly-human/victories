cd ~/Projects/victris/race/air-bot
for r in 1 2 3 4 5; do
python3 test/speed.py warm 2000000 2k1w2048n1024c31m7,2k0w2048n1024c31m7 14
python3 test/speed.py warm 2000000 2k0w2048n1024c31m7,2k1w2048n1024c31m7 14
done
echo END
