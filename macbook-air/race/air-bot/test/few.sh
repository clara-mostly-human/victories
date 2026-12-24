cd ~/Projects/victris/race/air-bot; export SPEED=$HOME/Projects/victris/race/whole-air/src/field-marshal/target/release/examples/speed
W=2k0w2048n1024c31m7,2k1w2048n1024c31m7
for f in 0 256 512 384 0 512 256; do GPUSEARCH_FEW=$f python3 test/speed.py few$f 2000000 $W 7; done
echo END
