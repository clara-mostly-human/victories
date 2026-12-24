import re,json,sys,os
S,OUT,M,X,FORM=sys.argv[1:6]
t=open(f'{S}/{X}-full-{M}.txt').read()
R=json.load(open(os.path.expanduser(f'~/Projects/victris/movement-data/onepass/{M}-guns6-dec23.json')))
a=[float(x) for x in re.search(r'what comes after a setup counts ([\d.]+) and ([\d.]+)',t).groups()]
rows={}
for m in re.finditer(r'power-up (ours|theirs), (\d+) more ticks \([^)]*\); on real positions ([\d.]+) and ([\d.]+), after a setup ([\d.]+) and ([\d.]+)',t):
    rows[m.group(1)+'-'+m.group(2)]={'mean':[float(m.group(3)),float(m.group(4))],'after':[float(m.group(5)),float(m.group(6))]}
P=dict(R['paid']); P['here']=0.25; P['after']=[[1,1],[1,1]]
out={'map':M+'-21','form':f'{M}-{X}, Dec 23: '+FORM,'a_tick_on':0.98,'clear':0.59,'setups':f'setups/{M}-5hp-dec23a.pack',
 'weapons':f'{M}-guns6-dec23-mean.f32 (the same as guns5) and {M}-guns6-dec23-waiting.f32: how often in a tick a setup is on that is not one with every weapon ready, same order',
 'paid':P,
 'paid_reads':'V = [G, L] of the place with no setup on it: what comes a tick later x 0.98, plus the weapons beside setups. after = here x V + (1 - here) x the mean below. ours started: G = min(ours[0] + ours[1] net_o, ours[2] + ours[3] net_o) + after G, L = cost[0] + after L, with theirs on too theirs[0] + theirs[1] net_t + after L; only theirs on: G = cost[1] + after G, L = theirs[0] + theirs[1] net_t + after L. net: sure net in hp as the pack holds it, 0 or less: no setup. In the table itself (a live turn that knows the real waits needs neither): a setup that is there with every weapon ready counts ready of the time, and in each tick one of ours and one of theirs is on with the chance in waiting.f32 and the net in other.',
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
t=open(f'{S}/{X}-pads-{M}.txt').read()
add={f'{m.group(1)}-{m.group(2)}':[float(m.group(3)),float(m.group(4))] for m in re.finditer(r'(one|both) in +(\d+) ticks: on the real places what we get +(-?[\d.]+) on average.*?\n +what they get +(-?[\d.]+) on average',t)}
mm=re.search(r'power-ups on (.*?); (\d+) homes with both mirrors, (\d+) with one',t)
out['pads']={'power':mm.group(1),'files':f'{M}-{X}-pads.tar: both-K and one-K, K 0 to 14 ticks before they come (0: they lie there), what they add to {M}-{X}-nobody, order, scale and use as in columns-5e-pads.json; homes: {mm.group(2)} (both), {mm.group(3)} (one)','mean':add}
json.dump(out,open(OUT,'w'),indent=1)
print(a,rows,len(out.get('both',{}).get('pairs',{})),len(add),mm.groups())
