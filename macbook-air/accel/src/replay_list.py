# replay_list.py GPU_SRC OUT: copies the .metal files to OUT and writes run.txt, the last-tick kernels in the order `chain` in last.rs has them
import re,sys,os,shutil,glob
src,out=sys.argv[1:3]; os.makedirs(out,exist_ok=True)
for f in glob.glob(src+'/*.metal'): shutil.copy(f,out)
s=open(src+'/last.rs').read()
c={k:int(v) for k,v in re.findall(r'^const ([LC]_\w+): i32 = (\d+);',s,re.M)}
b=s[s.index('pub(crate) fn chain('):]; b=b[:b.index('runs.to_vec()')]
c['B_LIM']=15
told={}
for names,vals in re.findall(r'let \(([^)]*)\) = \((as_told.*)\);',b): told.update(zip([x.strip() for x in names.split(',')],re.findall(r'as_told\((\d+)\)',vals)))
most=None
r=b[b.index('let runs = ['):]; r=re.sub(r'//.*','',r)
with open(out+'/run.txt','w') as f:
    for m in re.finditer(r'at_place\(([^)]*)\), (?:\w+::)*(\w+) as u32|kernel\("(\w+)"\), (as_told\(\d+\)|[^,\n]+)',r):
        if m[1]: f.write(f'@{c.get(m[1],m[1])} {c[m[2]]}\n'); continue
        n=m[4].strip(); t=re.match(r'as_told\((\d+)\)',n)
        if t: v=0xFF<<24|int(t[1])
        elif n in told: v=0xFF<<24|int(told[n])
        elif n=='1': v=1
        else: v={'same as u32':1,'2 * same as u32':2}[n]
        f.write(f'{m[3]} {v}\n')
