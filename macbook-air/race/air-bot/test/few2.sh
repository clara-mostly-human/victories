cd ~/Projects/victris/race/air-bot; export SPEED=$HOME/Projects/victris/race/whole-air/src/field-marshal/target/release/examples/speed
for f in 512 768 1000 1000 768 512; do GPUSEARCH_FEW=$f python3 test/speed.py few$f 2000000 2k0w2048n1024c31m7 10; done
echo END
