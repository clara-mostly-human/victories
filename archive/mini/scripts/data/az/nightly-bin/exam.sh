#!/bin/sh
# exam.sh MAP STAMP CANDIDATE.json [THREADS] [LINES]
# The loss exam (the owner Dec 20 03:40Z: "give it that scenario and see if it makes the same choice and scores
# the moves the same"). Grades a net on real positions from our own ladder games, judged by how they ended.
#   games: the cycle's losses on MAP (nightly-MAP/losses/STAMP/, from the corpus) and as many of the
#          same day's wins on MAP (taken from the corpus here), both bots
#   every tick of every game is decided again from the real position by the live net and by the
#          candidate (sbbench, same tracker and `decide` as the live bot; LINES lines a tick, default 20000)
#   the score of a net: over the last 80 ticks of each game, its value signed by the real result
#          (+value in a game we won, -value in one we lost), mean; and the same on the blind spots: the
#          ticks of those stretches where the LIVE net thought the other way (value >= 0 in a loss,
#          <= 0 in a win). Also how often the candidate sends a different turn from the live net there.
# Only our own fighters' decisions are graded; the other fighter's moves are never a target.
# Batch work: taskpolicy -b, nice 15, waits while the pause file exists.
MAP=$1; D=$2; CAND=$3; T=${4:-2}; LINES=${5:-20000}
V=/Volumes/Projects/victris/data/az; NB=$V/nightly-bin; H=$V/nightly-$MAP; R=/Volumes/Projects/victris
PAUSE=$HOME/Projects/victris/data/run/batch.pause; TPL=$V/scratch-adm2/tpl.json
SB=$R/data/build/target/release/sbbench
E=$H/exam/$D; mkdir -p $E/games $E/cand $E/live
while [ -e "$PAUSE" ]; do sleep 30; done
# games: the cycle's losses, and the same number of that day's wins (newest first)
: > $E/list.txt
for f in $H/losses/$D/*.jsonl.gz; do [ -s "$f" ] && gunzip -c $f > $E/games/$(basename $f .gz) && echo $E/games/$(basename $f .gz) >> $E/list.txt; done
nl=$(wc -l < $E/list.txt | tr -d ' ')
END=$(( $(date -u -j -f "%Y%m%d-%H%M" "$D" +%s) * 1000 ))
sqlite3 $R/data/fleet.db "select match_id from matches where map='$MAP' and bot in ('foot-soldier','field-marshal') and result='win' and voided=0 and ended_ms <= $END and ended_ms > $END-86400000 order by ended_ms desc;" > $E/wins.ids
nw=0; for id in $(cat $E/wins.ids); do [ $nw -ge $nl ] && break
  git -C $R/data/corpus-remote show origin/corpus:replays/$(echo $id | cut -c1-5)/$id.jsonl.gz 2>/dev/null | gunzip -c > $E/games/$id.jsonl 2>/dev/null
  if [ -s $E/games/$id.jsonl ]; then echo $E/games/$id.jsonl >> $E/list.txt; nw=$((nw+1)); else rm -f $E/games/$id.jsonl; fi; done
# books
mkdir -p $E/cand/net; cp $CAND $E/cand/net/$MAP.json
for k in live cand; do [ $k = live ] && dir=$H/live || dir=$E/cand/net
  python3 -c "
import json,sys; d=json.load(open('$TPL')); d.update(name='exam-$k', tree_pv_dir='$dir', tree_iters=$LINES, tree_ms=60000, tree_pv_wander=0.0, tree_pv_corner_shots=True, tree_pv_wall_shots=True, tree_pv_corner_maps=['columns-21','pillars-21']); json.dump(d, open('$E/exam-$k.json','w'), indent=1)"; done
# decisions, both nets, both of our fighters
for who in foot-soldier field-marshal; do
  taskpolicy -b nice -n 15 $SB --list $E/list.txt --who $who --book $E/exam-live.json --book $E/exam-cand.json --iters $LINES --threads $T --all --out $E/$who.jsonl > $E/$who.log 2>&1 < /dev/null
done
# grade
python3 - "$E" "$nl" "$nw" > $E/grade.txt <<'EOF'
import json,sys,glob,collections
E,nl,nw=sys.argv[1],int(sys.argv[2]),int(sys.argv[3])
rows=collections.defaultdict(dict); fin={}
for f in glob.glob(E+'/*-*.jsonl'):
    if f.endswith('-soldier.jsonl') or f.endswith('-marshal.jsonl'):
        for l in open(f):
            d=json.loads(l); rows[(d['g'],d['t'])][d['book']]=d
for g in set(k[0] for k in rows):
    fin[g]=max(t for (gg,t) in rows if gg==g)
S=collections.defaultdict(list); B=collections.defaultdict(list); diff=[0,0]; won={}
for (g,t),b in rows.items():
    if 'exam-live' not in b or 'exam-cand' not in b or t < fin[g]-80: continue
    lv,cv=b['exam-live'],b['exam-cand']
    if lv['value'] is None or cv['value'] is None: continue
    s=1 if lv['won'] else -1; won[g]=lv['won']
    S['live'].append(s*lv['value']); S['cand'].append(s*cv['value'])
    if s*lv['value'] <= 0:
        B['live'].append(s*lv['value']); B['cand'].append(s*cv['value'])
        diff[1]+=1; diff[0]+= (cv['sent']!=lv['sent'])
m=lambda x: sum(x)/len(x) if x else float('nan')
print(f"games {len(won)} ({sum(won.values())} won, {len(won)-sum(won.values())} lost; asked {nl} losses + {nw} wins); last-80 ticks graded {len(S['live'])}")
print(f"result-signed value, last 80 ticks: live {m(S['live']):+.3f}  candidate {m(S['cand']):+.3f}  (+1 = always called the real result)")
print(f"blind spots (live called it the wrong way): {len(B['live'])} ticks; live {m(B['live']):+.3f}  candidate {m(B['cand']):+.3f}; candidate sends a different turn on {diff[0]} of {diff[1]}")
EOF
cat $E/grade.txt
