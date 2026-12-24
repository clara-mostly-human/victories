import re,json,sys,os
S,OUT,M,X,FORM=sys.argv[1:6]
t=open(f'{S}/{X}-full-{M}.txt').read()
R=json.load(open(os.path.expanduser(f'~/Projects/victris/movement-data/onepass/{M}-guns10-dec23.json')))
a=[float(x) for x in re.search(r'what comes after a setup counts ([\d.]+) and ([\d.]+)',t).groups()]
rows={}
for m in re.finditer(r'power-up (ours|theirs), (\d+) more ticks \([^)]*\); on real positions ([\d.]+) and ([\d.]+), after a setup ([\d.]+) and ([\d.]+)',t):
    rows[m.group(1)+'-'+m.group(2)]={'mean':[float(m.group(3)),float(m.group(4))],'after':[float(m.group(5)),float(m.group(6))]}
C=R['paid']['classes']; P={'here':0.25,'classes':C}
out={'map':M+'-21','form':f'{M}-{X}, Dec 23: '+FORM,'a_tick_on':0.98,'clear':0.59,'setups':f'setups/{M}-5hp-dec23a.pack',
 'weapons':f'{M}-guns10-dec23-mean.f32: hp a tick without a setup, of [ours, theirs][shooter tile][other tile][other wait], tick 60 and later; {M}-guns10-dec23-kind.u8: the kind of that place, same order',
 'paid':P,
 'paid_reads':'Every hp of the games counts in one place. kind of a place for the one who shoots: 10 x band + may; band by distance: 1, 2, 3-4, 5-6, 7-8, 9-12, more (0 to 6); may, what the other can do: 1 if it can step now, plus 2 x (its dash: 0 ready, 1 back in 1-3, 2 in 4-6, 3 in 7-9, 4 later); 70: both on one tile. classes.of[0 ours, 1 theirs][kind] = [p: how often in a tick a setup begins that is on only because a weapon waits; ready: how often one there with every weapon ready really begins; own, cost: what the first kind brings its owner and the other, hp; base: what the second kind brings its owner on top of its net; ready_cost: and the other; lost: what share of all that is to come a tick there costs, as the other is slowed or stunned after it; long: ticks until both are free again]. A started setup of side q with sure net n (hp): its owner gets base + slope[q][0] min(n, 12) + slope[q][1] max(n - 12, 0) + after[q][0] A, the other ready_cost + after[q][1] A, A = 0.25 V + 0.75 mean (each its own number; mean: nobody.after below). If both sides have one with a net over 0, each gets the formula for its owner and no ready_cost. The hp of whoever has a power-up (own, cost, base, ready_cost as he gets them) x 1.5, not the slope part: the net already has it. V = [G, L] of the place with no setup: what comes a tick later x 0.98 x (1 - lost ours - lost theirs) + the weapons of mean.f32 (x 1.5 with a power-up). A live turn that knows the real waits needs neither p nor ready.',
 'after':'mean of the table for 3 ticks later over the real places (nobody: of itself); mean: of this table itself',
 'units':'hp; the .still files 512 to 1 hp','nobody':{'after':a,'mean':a},**rows}
p=f'{S}/{X}-both-{M}.txt'
if os.path.exists(p) and 'EXIT 0' in open(p).read():
    both={}
    for x in open(p).read().split('\nboth ')[1:]:
        m=re.match(r'(\d+) (\d+), after a setup ([\d.]+) ([\d.]+), on real positions ([\d.]+) ([\d.]+)',x)
        v={k:float(re.search(k+r'\s+(-?[\d.]+) on average',x).group(1)) for k in ('what we get','what they get','the difference ','a move by the sum costs')}
        both[m.group(1)+','+m.group(2)]={'add':[round(-v['what we get'],2),round(-v['what they get'],2)],'after':[float(m.group(3)),float(m.group(4))],'mean':[float(m.group(5)),float(m.group(6))]}
    out['both']={'how':'G(ours a, theirs b) = G(ours a) + G(theirs b) - G(nobody) + pairs[a,b].add[0], L the same with add[1]; hp','pairs':both}
# the power-ups on the board
t=open(f'{S}/8e2-pads-{M}.txt').read()
add={f'{m.group(1)}-{m.group(2)}':[float(m.group(3)),float(m.group(4))] for m in re.finditer(r'(one|both) in +(\d+) ticks: on the real places what we get +(-?[\d.]+) on average.*?\n +what they get +(-?[\d.]+) on average',t)}
mm=re.search(r'power-ups on (.*?); (\d+) homes with both mirrors, (\d+) with one',t)
out['pads']={'power':mm.group(1),'files':f'{M}-8e2-pads.tar: both-K and one-K, K 0 to 14 ticks before they come (0: they lie there), what they add to {M}-{X}-nobody, order and use as in columns-5e-pads.json, but the scale is 1/4 hp a step for one-K and 1/2 hp for both-K (before: 1/5, cut off at 25.4 hp); homes: {mm.group(2)} (both), {mm.group(3)} (one)','mean':add}
json.dump(out,open(OUT,'w'),indent=1)
print(a,rows,len(out.get('both',{}).get('pairs',{})),len(add),mm.groups())
