import json,sys,re
for f in sys.argv[1:]:
    t=open(f).read()
    m=[json.loads(l)['mill'] for l in t.splitlines() if l.startswith('{"mill"')]
    r=re.search(r'([\d.]+) real',t)
    if not m: print(f,'no mill',r and r.group(1)); continue
    m=m[-1]
    print(f"{f[5:]:22s} {r.group(1):>7s}s trips {m['trips']} rounds {m['rounds']} ones {m['ones']} missing {m['missing']} duos {m['duos']} played {m['played']/1e6:.2f}M pos {m['positions']} passes {m['deep']['passes']} led {m['led_cells'][3:6]} per round {1000*float(r.group(1))/m['rounds']:.2f} ms")
