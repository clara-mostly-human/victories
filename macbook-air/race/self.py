import re,sys,collections
L=open(sys.argv[1]).read().split('\n')
rows=[]
for l in L:
    m=re.match(r'^([ +!:|]*)(\d+) (.*)$',l)
    if m: rows.append((len(m.group(1)),int(m.group(2)),m.group(3)))
# only the thread with mill in it: inclusive time by function, once per stack
inc=collections.Counter(); C=collections.Counter(); st=[]; on=False
for i,(d,c,f) in enumerate(rows):
    if 'Thread_' in f: on=False
    while st and st[-1][0]>=d: st.pop()
    name=re.sub(r'\s+\(in.*','',f)[:110]
    name=re.sub(r'^_RN\w*?(\d+)(\w+)$',lambda m:m.group(2)[-60:],name)
    if name not in [s[1] for s in st]: inc[name]+=c
    st.append((d,name))
    ch=0;k=i+1
    if k<len(rows) and rows[k][0]>d:
        cd=rows[k][0]
        while k<len(rows) and rows[k][0]>d:
            if rows[k][0]==cd: ch+=rows[k][1]
            k+=1
    if c>ch: C[name+' '+(re.search(r'(\w+\.rs:\d+)',f) or [''])[0]]+=c-ch
print('inclusive'); [print(v,k) for k,v in inc.most_common(45)]
print('self'); [print(v,k) for k,v in C.most_common(25)]
