# per-core load over N seconds (cpu 0-5 slow, 6-9 fast on this M5? printed raw), via host_processor_info
import ctypes,time,sys
lib=ctypes.CDLL('/usr/lib/libSystem.dylib'); lib.mach_host_self.restype=ctypes.c_uint
def snap():
    n=ctypes.c_uint(); info=ctypes.POINTER(ctypes.c_int)(); cnt=ctypes.c_uint()
    assert lib.host_processor_info(lib.mach_host_self(),2,ctypes.byref(n),ctypes.byref(info),ctypes.byref(cnt))==0
    return [[info[i*4+k]&0xffffffff for k in range(4)] for i in range(n.value)]
a=snap(); time.sleep(float(sys.argv[1])); b=snap()
o=[]
for x,y in zip(a,b):
    d=[(q-p)&0xffffffff for p,q in zip(x,y)]; o.append(100*(1-d[2]/max(1,sum(d))))
print('busy % by core:',' '.join(f'{v:.0f}' for v in o),'| mean',round(sum(o)/len(o),1))
