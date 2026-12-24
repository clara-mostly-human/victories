# level.py: macOS's memory level 50 times a second; a line for every spell at 2 (warning) or 4 (critical): when, how long, and the pages free at its start
import ctypes,time,subprocess,os
c=ctypes.CDLL(None); v=ctypes.c_int(0); n=ctypes.c_size_t(4)
def get(name):
    v.value=0; n.value=4; c.sysctlbyname(name,ctypes.byref(v),ctypes.byref(n),None,0); return v.value
since=None; top=1; f=open('level.log','a',buffering=1); f.write(time.strftime('%H:%M:%S')+' begins\n')
while not os.path.exists('press.stop'):
    l=get(b'kern.memorystatus_vm_pressure_level')
    if l>1:
        if since is None:
            since=time.time(); top=l; free=get(b'vm.page_free_count')//64
        top=max(top,l)
    elif since is not None:
        d=time.time()-since
        who=subprocess.run("ps -axo rss,comm | awk '/ownplay/ {o+=$1; next} /node|[Pp]ython/ {b+=$1; k++; next} /Brave|Chrome/ {w+=$1; next} {a+=$1} END {printf \"training %d, node and python %d (%d), browsers %d, else %d MB\",o/1024,b/1024,k,w/1024,a/1024}'; memory_pressure -Q | tail -1",shell=True,capture_output=True,text=True).stdout.replace('\n','; ')
        f.write(f"{time.strftime('%H:%M:%S',time.localtime(since))} level {top} for {d:.2f} s; {free} MB free at once; just after: {who}\n"); since=None
    time.sleep(.02)
