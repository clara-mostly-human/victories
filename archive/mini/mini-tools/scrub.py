import os,re,sys
R=[(re.compile(rb'$HOME'),b'$HOME'),(re.compile(rb'192\.168\.1\.192'),b'AIR_ADDRESS'),(re.compile(rb'(?i)[A-Za-z0-9-]{0,20}the-mini(?:\.local)?'),b'the-mini'),(re.compile(rb'\b[Mm]ike\b'),b'the owner')]
n=0
for d,_,fs in os.walk(sys.argv[1]):
    for f in fs:
        p=os.path.join(d,f); s=open(p,'rb').read(); t=s
        for a,b in R: t=a.sub(b,t)
        if t!=s: open(p,'wb').write(t); n+=1
print('changed',n)
