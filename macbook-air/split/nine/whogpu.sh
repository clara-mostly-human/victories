#!/bin/zsh
# who used the GPU over the last SECONDS: GPU time a process, from the driver's own counters
f() { ioreg -r -c AGXDeviceUserClient -l -w0 2>/dev/null | python3 -I -c '
import sys,re,collections
t=collections.Counter(); who=None
for l in sys.stdin:
    m=re.search(r"\"IOUserClientCreator\" = \"pid (\d+), ([^\"]*)\"",l)
    if m: who=m[1]+" "+m[2]
    for g in re.findall(r"\"accumulatedGPUTime\"=(\d+)",l): t[("x",len(t)) if who is None else who]+=int(g)
for k,v in t.items(): print(k,v,sep="\t")'; }
f > /tmp/claude-502/whogpu.a; sleep ${1:-2}; f > /tmp/claude-502/whogpu.b
python3 -I - ${1:-2} <<'P'
import sys
r=lambda p:{l.rsplit("\t",1)[0]:int(l.rsplit("\t",1)[1]) for l in open(p)}
a,b=r("/tmp/claude-502/whogpu.a"),r("/tmp/claude-502/whogpu.b"); s=float(sys.argv[1])
for k,v in sorted(((k,v-a.get(k,0)) for k,v in b.items()),key=lambda x:-x[1])[:6]: print("%5.1f%% %s"%(v/s/1e7,k))
P
