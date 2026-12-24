# logs the three bots' memory every 15 s and stops with ALERT at a limit (MB) or when little swap is free
import subprocess as sp,re,time
L='/private/tmp/claude-501/s/780094771699/scratchpad/st-mem.log'; LIM={'spy-master':3500,'shock-trooper':2500,'foot-soldier':5500}
run=lambda *a: sp.run(a,capture_output=True,text=True).stdout
def mb(bot):
    p=run('pgrep','-f',f'releases/.*/marshal --bot {bot}').split()
    m=p and re.search(r'Footprint: ([\d.]+) ([KMG])B',run('footprint','-p',p[0]))
    return int(float(m[1])*{'K':1/1024,'M':1,'G':1024}[m[2]]) if m else 0
last={}
while True:
    v={b:mb(b) for b in ('shock-trooper','spy-master','foot-soldier')}; fr=float(re.search(r'free = ([\d.]+)M',run('sysctl','-n','vm.swapusage'))[1])
    open(L,'a').write(f"{time.strftime('%T',time.gmtime())} st {v['shock-trooper']} spy {v['spy-master']} fs {v['foot-soldier']}\n")
    bad=[(b,x) for b,x in v.items() if x>LIM[b]]
    if bad and bad[0][0] in last or fr<250: print(time.strftime('%T',time.gmtime()),'ALERT',bad,'swap free',fr); break
    last=dict(bad); time.sleep(15)
