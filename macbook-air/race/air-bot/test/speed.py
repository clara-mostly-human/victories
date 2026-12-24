# speed.py NAME ROOM WAYS [TICKS]: runs the example `speed` with one bot and prints, for every way, the new lines a move and the mean clock of the busy fast core, GPU clock and watts meanwhile.
import subprocess,sys,re,time,os,threading
B=os.path.expanduser('~/Projects/victris/race/air-bot'); CHIP=os.path.expanduser('~/Projects/victris/split/join/load/chip')
P=[1308,1620,1932,2232,2508,2784,3024,3252,3456,3624,3768,3888,4008,4092,4176,4260,4332,4404,4464]
raw=subprocess.run(['ioreg','-l','-w0','-r','-n','pmgr'],capture_output=True,text=True).stdout
import struct
m=re.search(r'"voltage-states5-sram" = <([0-9a-f]+)>',raw); b=bytes.fromhex(m[1]); P=[struct.unpack('<I',b[i:i+4])[0]/1000 for i in range(0,len(b)-7,8)]
m=re.search(r'"voltage-states9-sram" = <([0-9a-f]+)>',raw); b=bytes.fromhex(m[1]); G=[struct.unpack('<I',b[i:i+4])[0] for i in range(0,len(b)-7,8)]
def clock():
    t=subprocess.run([CHIP,'3'],capture_output=True,text=True).stdout
    def mean(rows,F,key):
        s=w=0
        for r in rows:
            for a,x in re.findall(key,r): s+=F[int(a)]*float(x); w+=float(x)
        return s/w if w else 0
    p=mean([l for l in t.split('\n') if re.search(r' PCPU\d ',l) and 'Core Perf' in l],P,r'V(\d+)P\d+ (\d+)%')
    g=mean([l for l in t.split('\n') if ' GPUPH ' in l],G,r'\bP(\d+) (\d+)%')
    w=lambda n: float((re.search(r'power '+n+r' +([\d.]+) W',t) or [0,0])[1])
    return p,g,w('CPU Energy'),w('GPU Energy')
name,room,ways=sys.argv[1:4]; ticks=sys.argv[4] if len(sys.argv)>4 else '12'
env=dict(os.environ,GPUSEARCH_BUSY='1')
p=subprocess.Popen([os.environ.get('SPEED',B+'/field-marshal/target/release/examples/speed'),B+'/data/scout-nets/isolation-c220-p200-a70','450','100',room,ticks,ways],stdout=subprocess.PIPE,stderr=subprocess.STDOUT,text=True,env=env)
seen=[]; stop=False
def look():
    while not stop:
        t=time.time(); seen.append((t,)+clock())
th=threading.Thread(target=look); th.start(); last=time.time()
for l in p.stdout:
    m=re.match(r'(\S+), (\S+), (\d+) moves of 450 ms: (\d+) new lines a move on top of (\d+) kept',l)
    if m:
        now=time.time(); c=[x for x in seen if x[0]>=last+1 and x[0]+3<=now+.5] or seen[-1:] or [(0,0,0,0,0)]
        a=[sum(x[i] for x in c)/len(c) for i in range(1,5)]
        r=re.search(r'(\d+) more in .*?; (\d+) batches of (\d+) positions, (\d+)%.*the core waits (\d+)%',l)
        print(time.strftime('%H:%M:%S'),name,m[1],m[2],'new',m[4],'kept',m[5],'core %.2f GHz, GPU %.0f MHz, CPU %.1f W, GPU %.1f W'%(a[0]/1000,a[1]/1e6 if a[1]>1e5 else a[1],a[2],a[3]),'lines a million cycles %.0f'%(int(m[4])/(.45*a[0])) if a[0] else '','| waiting %s, %s batches of %s, known %s%%, waits %s%%'%(r.groups() if r else ('?',)*5),flush=True); last=now
    elif 'GPU at work' in l: print('   ',l.strip(),flush=True)
stop=True; th.join(); print(name,'exit',p.wait(),flush=True)
