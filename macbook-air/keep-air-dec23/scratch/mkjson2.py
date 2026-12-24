import re,json,sys,os
S=sys.argv[1]
t=open(S+'/final.txt').read()
a=[float(x) for x in re.search(r'what comes after a setup counts ([\d.]+) and ([\d.]+)',t).groups()]
hab=open(S+'/habrun.txt').read()
def rows(t):
    out={}
    for m in re.finditer(r'power-up (ours|theirs), (\d+) more ticks \([^)]*\); on real positions ([\d.]+) and ([\d.]+), after a setup ([\d.]+) and ([\d.]+)',t):
        out[m.group(1)+'-'+m.group(2)]={'mean':[float(m.group(3)),float(m.group(4))],'after':[float(m.group(5)),float(m.group(6))]}
    return out
out={'map':'columns-21','form':'columns-5c, Dec 23, 4:20 AM',
 'share':0.35,'a_tick_on':0.98,'clear':0.59,
 'weapons':'gun + push with wall + frost, for each the ready rate x the share of all ticks (setups left out) in which that weapon was ready in that class, summed; hp over all ticks, x1.5 while the shooter\'s power-up runs; by [ours, theirs][shooter\'s tile][other\'s tile][other\'s wait], the same for every readiness; nothing added on a tick in which a setup is played. The numbers: columns-guns3-dec23-mean.f32',
 'after_a_setup':{'ours started':{'G':'min(1.65 net_ours - 2.6, 0.6 net_ours + 11.3) + 1.03 after[0]','L':'3.15 + 1.05 after[1]; with theirs on too 3.35 + 1.05 net_theirs + 1.07 after[1]'},
   'only theirs':{'G':'2.2 + 1.065 after[0]','L':'3.35 + 1.05 net_theirs + 1.07 after[1]'},
   'net':'the setup\'s sure net in hp as the pack holds it, nothing multiplied'},
 'after':'mean of the table for 3 ticks later over the real places (nobody: of itself); mean: of this table itself',
 'units':'hp; the .still files 512 to 1 hp',
 'nobody':{'after':a,'mean':a},**rows(t)}
P=S+'/both2.txt'
if os.path.exists(P) and 'EXIT 0' in open(P).read():
    both={}
    for x in open(P).read().split('\nboth ')[1:]:
        m=re.match(r'(\d+) (\d+), after a setup ([\d.]+) ([\d.]+), on real positions ([\d.]+) ([\d.]+)',x)
        v={k:float(re.search(k+r'\s+(-?[\d.]+) on average',x).group(1)) for k in ('what we get','what they get','the difference ','a move by the sum costs')}
        both[m.group(1)+','+m.group(2)]={'add':[round(-v['what we get'],2),round(-v['what they get'],2)],'after':[float(m.group(3)),float(m.group(4))],'mean':[float(m.group(5)),float(m.group(6))]}
        print(m.group(1),m.group(2),v)
    out['both']={'how':'G(ours a, theirs b) = G(ours a) + G(theirs b) - G(nobody) + pairs[a,b].add[0], L the same with add[1]; hp','pairs':both}
json.dump(out,open(sys.argv[2],'w'),indent=1)
print({k:v for k,v in out.items() if '-' in k and isinstance(v,dict)},len(out.get('both',{}).get('pairs',{})))
