import glob,re,math
w=l=d=0; ch=hid=0; per={}
for f in sorted(glob.glob('/Users/me/Projects/victris/split/join/games/out/L3-*.txt')):
    t=open(f).read(); m=re.search(r'^A (\d+) - B (\d+) - draws (\d+)',t,re.M)
    if not m: continue
    a,b,c=map(int,m.groups()); w+=a;l+=b;d+=c; k=re.search(r'L3-(\w+)',f)[1]; p=per.setdefault(k,[0,0,0]); p[0]+=a;p[1]+=b;p[2]+=c
    s=re.search(r'SOLVER A out of sight: (\d+) turns.*changed (\d+)',t)
    if s: hid+=int(s[1]); ch+=int(s[2])
n=w+l+d
if n:
    p=(w+d/2)/n; print(f'{n} games: {w} won, {l} lost, {d} drawn, {100*p:.0f}% +-{196*math.sqrt(max(p*(1-p),.01)/n):.0f}; {ch} moves changed on {hid} hidden turns',per)
else: print('no games yet')
