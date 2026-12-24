# every 5 s: free share, swap used, pages swapped and compressed so far, and each bot's footprint in MB: mem.py OUT
import ctypes,re,subprocess as sp,sys,time
L=ctypes.CDLL('/usr/lib/libproc.dylib'); B=(ctypes.c_uint64*80)(); o=open(sys.argv[1],'a')
R=lambda *a:sp.run(a,capture_output=True,text=True).stdout
while True:
    v=dict(re.findall(r'"?([A-Za-z -]+)"?:\s+(\d+)\.',R('vm_stat'))); s=re.search(r'used = ([\d.]+)M',R('sysctl','vm.swapusage'))[1]; f=re.search(r'(\d+)%',R('memory_pressure').splitlines()[-1])[1]; m={}
    for l in R('ps','-axo','pid=,command=').splitlines():
        p,c=l.split(None,1)
        k=c.split('--bot ')[1].split()[0] if 'marshal --bot ' in c else 'engine' if 'release/examples/speed' in c else None
        if k and not L.proc_pid_rusage(int(p),6,ctypes.byref(B)): m[k]=m.get(k,0)+round(B[2:][7]/1e6)
    print(int(time.time()),f,s,v.get('Swapins'),v.get('Swapouts'),v.get('Compressions'),v.get('Decompressions'),m,file=o,flush=True); time.sleep(5)
