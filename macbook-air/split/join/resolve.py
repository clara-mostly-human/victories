# settles the disagreements of the merge: python3 -I resolve.py REPO
import sys,re
R=sys.argv[1]+'/field-marshal/'
def solve(path, how):
    s=open(R+path).read()
    # (the common ancestor may itself hold marks of a merge, nine signs long; only seven signs at the start of a line count)
    out=[];mode=0;k=0;o=[];t=[]
    for l in s.splitlines(True):
        if re.match(r'<<<<<<< ',l): mode=1;o=[];t=[];continue
        if mode and re.match(r'\|\|\|\|\|\|\| ',l): mode=2;continue
        if mode and re.match(r'=======$',l): mode=3;continue
        if mode and re.match(r'>>>>>>> ',l):
            out+=how[k](o,t); k+=1; mode=0; continue
        if mode==1:o.append(l)
        elif mode==3:t.append(l)
        elif mode==0:out.append(l)
    assert k==len(how),(path,k,len(how))
    open(R+path,'w').write(''.join(out))
ours=lambda o,t:o
theirs=lambda o,t:t
both=lambda o,t:o+t
N=', w: 0.0, key: 0, ways: 1, read: 0, asked: 0, held: 0, was: None, before: 0 }'
def nodes(o,t): return [re.sub(r'(Node \{[^}]*known: (?:None|known\.map\(Box::new\))) \}',lambda m:m.group(1)+N,l) for l in o]
def sight(o,t): return nodes(o,t)+t[1:]
def lead(o,t):
    i=next(k for k,l in enumerate(t) if 'self.show_root();' in l)
    return o+t[i:]
solve('Cargo.toml',[lambda o,t:['members = ["crates/engine", "crates/conformance", "crates/bot", "crates/fleet", "crates/gpunet", "crates/gpusearch", "crates/gpu"]\n']])
solve('crates/bot/src/lib.rs',[both])
solve('crates/engine/src/pvnet.rs',[ours,ours])
if len(sys.argv)>2: print('x')
solve('crates/engine/src/pvsearch.rs',eval(open(sys.argv[1]+'/../pvsearch.how').read()))
