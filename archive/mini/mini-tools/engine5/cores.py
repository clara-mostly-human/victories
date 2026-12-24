# logs processor time and fast-core time of the live bots, the test bots and any compiler, every second: cores.py OUT
import ctypes,subprocess as sp,sys,time
L=ctypes.CDLL('/usr/lib/libproc.dylib'); B=(ctypes.c_uint64*80)()
def use(p):
    if L.proc_pid_rusage(p,6,ctypes.byref(B)): return None
    r=B[2:]  # after the uuid
    return (r[0]+r[1])*125/3e9,(r[36]+r[37])*125/3e9
out=open(sys.argv[1],'a')
while True:
    n=time.time()
    for l in sp.run(['ps','-axo','pid=,command='],capture_output=True,text=True).stdout.splitlines():
        p,c=l.split(None,1)
        if 'marshal --bot ' in c: k=c.split('--bot ')[1].split()[0]
        elif 'release/examples/speed' in c: k='test-'+('engine' if '4k1w' in c else 'gpu')
        elif '/rustc' in c or 'clang' in c or 'target-test' in c: k='build'
        else: continue
        u=use(int(p))
        if u: print(f'{n:.2f} {k} {p} {u[0]:.3f} {u[1]:.3f}',file=out,flush=True)
    time.sleep(max(0,1-(time.time()-n)))
