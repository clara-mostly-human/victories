cd /Users/me/Projects/victris/race
while [ -e ../split/gpu-in-use ]; do sleep 0.5; done
echo "use-the-airs-whole-chip: check of the crash fix, about 70 s" > gpu-long-run
(T=k59.ticks ./g59.sh k59_5_w23o grow3-w23 60 --mill-paths 4 --win 0 > /dev/null 2>&1 &)
sleep 65; kill $(pgrep -f "bin/fed/grow3-w23 .*k59_5_w23o.jsonl"); rm -f gpu-long-run; date
python3 cmp2.py runs/k59_5_w23o.jsonl runs/kc5.jsonl; grep -v "cycles\|instr" runs/k59_5_w23o.err | cut -c1-330 | head -30
