import json,sys
A=[json.loads(l) for l in open('turns/today.jsonl')]; B={(d['game'],d['tick']):d for d in map(json.loads,open('turns/waiting.jsonl'))}
print('game tick hp | today said solved off | waiting said solved off | lines today/waiting | table')
sa=sb=n=0; bad=[[],[]]
for d in A:
    w=B.get((d['game'],d['tick']))
    two=d['table'][0]>1 and d['table'][1]>1
    if not w: continue
    oa,ob=d['said']-d['solved'],w['said']-w['solved']
    if two:
        n+=1; sa+=abs(oa); sb+=abs(ob)
        for k,o in ((0,oa),(1,ob)):
            if abs(o)>.03: bad[k].append((d['game'][:8],d['tick'],round(o,3)))
    print(d['game'][:8],d['tick'],d['hp'],'|',*(f'{x:+.3f}' for x in (d['said'],d['solved'],oa)),'|',*(f'{x:+.3f}' for x in (w['said'],w['solved'],ob)),'|',d['lines'],w['lines'],'|',d['table'],'' if two else 'one side has one turn')
print(n,'with a choice; mean off today',round(sa/n,4),'waiting',round(sb/n,4)); print('today >.03',bad[0]); print('waiting >.03',bad[1])
