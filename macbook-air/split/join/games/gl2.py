import json,math
R=[json.loads(l) for l in open('/Users/me/Projects/victris/split/join/games/l2chg.graded.jsonl')]
g=lambda r,n:next((u['gives_up'] for u in r['by'] if u['ticks']==n),None)
def ms(l): m=sum(l)/len(l); return f'{m:+.1f} ± {1.96*math.sqrt(sum((v-m)**2 for v in l)/max(1,len(l)-1)/len(l)):.1f}, sum {sum(l):+.0f}'
print(len(R),'changed moves in',len({(r['map'],r['game'],r['x']) for r in R}),'games')
for n in (3,4,5):
    x=[g(r,n) for r in R if g(r,n)]; d=[a[0]-a[1] for a in x]; print(n,'ticks:',len(x),'saved',ms(d),'; better',sum(v>.5 for v in d),'worse',sum(v<-.5 for v in d))
