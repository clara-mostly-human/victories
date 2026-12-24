cd ~/Projects/victris/race/air-bot
for r in 1 2; do
python3 test/speed.py hot 2000000 2k0w2048n1024c31m7,1k0w2048n1024c31m7,1k1w2048n1024c31m7 14
python3 test/speed.py hot 2000000 1k1w2048n1024c31m7,1k0w2048n1024c31m7,2k0w2048n1024c31m7 14
done
echo END
