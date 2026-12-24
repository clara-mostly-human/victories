# clock.py FILE: every 5 s the mean clock of the busy fast cores, how many cores' worth they were busy, GPU clock and watts, until the file `halt` is there
import subprocess,re,struct,os,sys,time
raw=subprocess.run(['ioreg','-l','-w0','-r','-n','pmgr'],capture_output=True,text=True).stdout
def tab(n,d):
    b=bytes.fromhex(re.search('"'+n+r'" = <([0-9a-f]+)>',raw)[1]); return [struct.unpack('<I',b[i:i+4])[0]/d for i in range(0,len(b)-7,8)]
P,G=tab('voltage-states5-sram',1e6),tab('voltage-states9-sram',1e6)
if P[-1]<1: P=[x*1e3 for x in P]
if P[-1]>100: P=[x/1e3 for x in P]
while not os.path.exists('halt'):
    t=subprocess.run([os.path.expanduser('~/Projects/victris/split/join/load/chip'),'4'],capture_output=True,text=True).stdout
    def mean(rows,F,key):
        s=w=0
        for r in rows:
            for a,x in re.findall(key,r): s+=F[int(a)]*float(x); w+=float(x)
        return (s/w if w else 0),w/100
    p,n=mean([l for l in t.split('\n') if re.search(r' PCPU\d ',l) and 'Core Perf' in l],P,r'V(\d+)P\d+ (\d+)%')
    g,_=mean([l for l in t.split('\n') if ' GPUPH ' in l],G,r'\bP(\d+) (\d+)%')
    w=lambda k: float((re.search('power '+k+r' +([\d.]+) W',t) or [0,0])[1])
    print(time.strftime('%H:%M:%S'),'fast cores %.2f GHz, %.1f busy, GPU %.0f MHz, CPU %.1f W, GPU %.1f W, neural %.1f W'%(p,n,g,w('CPU Energy'),w('GPU Energy'),w('ANE')),file=open(sys.argv[1],'a'))
