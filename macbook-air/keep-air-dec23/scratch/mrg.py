import re
parts=re.compile(r'<<<<<<< HEAD\n(.*?)=======\n(.*?)>>>>>>> 314070732\n',re.S)
p='bin/grow3.rs'; s=open(p).read()
n=[0]
def f(m):
    n[0]+=1; a,b=m.group(1),m.group(2)
    if n[0]==1: return a+'\n'+b
    if n[0]==2:
        return '''    if let Some(l) = c.last.filter(|_| r == 1 && !c.full) {
        let n = last(c, &l, s);
        let v = n.v;
        keep(c, s, r, v, &n.xs, &n.ys);
        if let Some((near, wk)) = shared {
            near.worths.put(wk, Worth { v, floor: [0; 2] });
            near.worths.put(c.win.key(s, 1 - c.x, r).0, Worth { v: -v, floor: [0; 2] });
        }
        c.memo.insert(k, n);
        return v;
    }
'''+b
    if n[0]==4: return a+"                }\n"+b
    if n[0]==5: return b.replace("gpu: None, last,","gpu: None, aside: None, last,")
    if n[0]==6: return a.rstrip('\n')+' "slabs": '+b.split('"slabs": ')[1]
    if n[0]==7:
        i=b.index('                let mut line = line;')
        return a+b[i:]
    l=a.split('\n')
    i=[k for k,t in enumerate(l) if t.strip().startswith('let Some(x) = (0..2)')]
    assert len(i)==1; i=i[0]; assert 'let stem' in l[i+1]
    ind=l[i][:len(l[i])-len(l[i].lstrip())]
    l[i:i+2]=[l[i+1],ind+'let seat = seats.get(&(stem.clone(), *tick)).copied();',ind+'let Some(x) = seat.or_else(|| (0..2).find(|&x| named(&vs, &r.bots[1 - x]))) else { continue };']
    return '\n'.join(l)
s=parts.sub(f,s); assert n[0]==7
open(p,'w').write(s)
