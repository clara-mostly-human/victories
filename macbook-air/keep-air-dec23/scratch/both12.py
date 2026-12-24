# guns12: both sides with songbird's own hp a tick, setups and use (what the turns were played by)
import json,sys
M='/Users/me/Projects/victris/movement-data/onepass/'; m=sys.argv[1]
for f in ('mean','weapons','fit','waiting'):
    b=open(f'{M}{m}-guns11-dec23-{f}.f32','rb').read(); h=len(b)//2
    open(f'{M}{m}-guns12-dec23-{f}.f32','wb').write(b[h:]*2)
j=json.load(open(f'{M}{m}-guns11-dec23.json')); p=j['paid']
print(list(p))
c=p['classes']
for k in ('of','slope','after'): c[k]=[c[k][1],c[k][1]]
h=p['hot']
for k in ('begin','warm','waits'): h[k]=[h[k][1],h[k][1]]
json.dump(j,open(f'{M}{m}-guns12-dec23.json','w'))
