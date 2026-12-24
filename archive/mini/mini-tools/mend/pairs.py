import re,statistics as st,random
D={}; w=None
for f in('b4b2xaxat','b45qbn0bv'):
    for l in open(f'/private/tmp/claude-501/-Volumes-Projects-infra-ha/d709f834-ce23-484e-912a-69534535f8e0/tasks/{f}.output'):
        m=re.match(r'list (\d), (\d)',l)
        if m: w=(int(m[2]),m[1])
        m=re.match(r'(\S+), 2k1.*?: (\d+) new',l)
        if m: D[m[1],w[0],w[1]]=int(m[2])
random.seed(1)
for p in('columns-21','pillars-21','arena-21'):
    R=[(D[p,i,'0'],D[p,i,'1']) for i in range(1,10) if (p,i,'0') in D and (p,i,'1') in D]
    b=sorted(sum(y for _,y in s)/sum(x for x,_ in s) for s in([random.choice(R) for _ in R] for _ in range(4000)))
    print(p,len(R),'pairs, off',round(st.mean(x for x,_ in R)),'on',round(st.mean(y for _,y in R)),'ratio %.2f (90%% %.2f-%.2f)'%(sum(y for _,y in R)/sum(x for x,_ in R),b[200],b[-200]),' '.join('%.2f'%(y/x) for x,y in R))
