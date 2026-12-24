# proxy.py IN OUT: passes a connection on and stalls it as bad Wi-Fi would: 5% of the pieces 300 ms, one stall of 4 s each 40 s
import socket,sys,threading,time,random
s=socket.create_server(('127.0.0.1',int(sys.argv[1]))); t0=time.time(); random.seed(3)
def pump(a,b):
    try:
        while True:
            x=a.recv(65536)
            if not x: break
            if random.random()<.05: time.sleep(.3)
            k=(time.time()-t0)%40
            if 30<k<34: time.sleep(34-k)
            b.sendall(x)
    except OSError: pass
    for c in(a,b):
        try: c.shutdown(2)
        except OSError: pass
while True:
    a,_=s.accept()
    try: b=socket.create_connection(('127.0.0.1',int(sys.argv[2])))
    except OSError: a.close(); continue
    for c in(a,b): c.setsockopt(socket.IPPROTO_TCP,socket.TCP_NODELAY,1)
    threading.Thread(target=pump,args=(a,b),daemon=True).start(); threading.Thread(target=pump,args=(b,a),daemon=True).start()
