# build, copy to NAME, run the test position: go.sh NAME [args]
S=/private/tmp/claude-502/s/621602841417/scratchpad
n=$1; shift
(nohup zsh $S/b2t.sh $S/wd.out > /dev/null 2>&1 &); for i in {1..11}; do sleep 5; grep -q "^EXIT" $S/wd.out && break; done
grep -E "^(error|warning)" -A9 $S/wd.out | head -70; tail -1 $S/wd.out
grep -q "^EXIT 0" $S/wd.out || exit 1
cd /Users/me/Projects/victris/race; for i in {1..5}; do [ -e ../split/gpu-in-use ] || break; sleep 1; done; [ -e ../split/gpu-in-use ] && { cat ../split/gpu-in-use; exit 2; }
cp bin/fed/grow3-trio bin/fed/grow3-$n
T=oneA.ticks VLAST_PROF=1 ./g59.sh oneA_$n grow3-$n 40 $* > /dev/null 2>&1; python3 st.py oneA_$n; grep "^WHYS\|^CELLS d 5" runs/oneA_$n.err; grep -o '"tiles":{[^}]*}' runs/oneA_$n.err; grep "^NEED" runs/oneA_$n.err | cut -c1-60 | awk '{k=$3" "$5; if(!(k in a)){o[++c]=k}; a[k]=a[k]" "$6} END{for(i=1;i<=c;i++)print o[i],a[o[i]]}'; python3 cmp2.py runs/oneA_$n.jsonl runs/kc5.jsonl | tail -1; date
