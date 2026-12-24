import re,json,sys
S=sys.argv[1]
b=open(S+'/both.txt').read().split('\nboth ')[1:]
both={}
for x in b:
    m=re.match(r'(\d+) (\d+), after a setup ([\d.]+) ([\d.]+), on real positions ([\d.]+) ([\d.]+)',x)
    v={k:float(re.search(k+r'\s+(-?[\d.]+) on average',x).group(1)) for k in ('what we get','what they get','the difference ','a move by the sum costs')}
    both[m.group(1)+','+m.group(2)]={'add':[round(-v['what we get'],2),round(-v['what they get'],2)],'after':[float(m.group(3)),float(m.group(4))],'mean':[float(m.group(5)),float(m.group(6))]}
    print(m.group(1),m.group(2),v)
t=open(S+'/running.txt').read()
blocks={}
for m in re.finditer(r'power-up (ours|theirs), (\d+) more ticks \([^)]*\); on real positions ([\d.]+) and ([\d.]+), after a setup ([\d.]+) and ([\d.]+)',t):
    blocks[m.group(1)+'-'+m.group(2)]={'after':[float(m.group(5)),float(m.group(6))],'mean':[float(m.group(3)),float(m.group(4))]}
out={'nobody':{'after':[34.281643,21.520159],'mean':[round(34.281643/.85,3),round(21.520159/.85,3)]},**blocks,
 'both':{'how':'G(ours a, theirs b) = G(ours a) + G(theirs b) - G(nobody) + pairs[a,b].add[0], L the same with add[1]; hp','pairs':both}}
json.dump(out,open(sys.argv[2],'w'),indent=1)
print(len(blocks),len(both))
