# logs every 5 s the processor share of everything that isn't ours (bots, my tests, the system) and stops with FOREIGN when the 3D checks take more than 1.5 cores for a minute
import subprocess as sp,time
L=open('/private/tmp/claude-501/s/780094771699/scratchpad/foreign.log','a'); n=0
while True:
    cad=oth=0
    for l in sp.run(['ps','-axo','%cpu=,command='],capture_output=True,text=True).stdout.splitlines():
        u,c=l.strip().split(None,1); u=float(u)
        if '526327312941' in c or 'claude-cad' in c: cad+=u
        elif u>30 and not any(x in c for x in('marshal --bot','victris','rustc','WindowServer','fleet')): oth+=u
    print(int(time.time()),round(cad),round(oth),file=L,flush=True); n=n+1 if cad>150 else 0
    if n>=12: print(time.strftime('%T',time.gmtime()),'FOREIGN',cad); break
    time.sleep(5)
