# rtt.py ADDRESS PORT TURNS HOLD_MS: round trips as in play: a frame as large as a real one goes out, the answer comes HOLD_MS later, the next frame 60 ms after it
import socket,json,sys,time
A,P,N,H=sys.argv[1],int(sys.argv[2]),int(sys.argv[3]),float(sys.argv[4])
c=socket.create_connection((A,P),10); c.setsockopt(socket.IPPROTO_TCP,socket.TCP_NODELAY,1); c.settimeout(10)
c.sendall(b'{"link":"echo"}\n'); f=c.makefile('rb'); R=[]; pad='x'*1300
for i in range(N):
    t=time.monotonic(); c.sendall((json.dumps({'tick':i,'hold_ms':H,'pad':pad})+'\n').encode()); d=json.loads(f.readline()); R.append((time.monotonic()-t)*1000-d['held_ms']); time.sleep(.06)
    if i%100==99: print(time.strftime('%T'),i+1,'worst so far',round(max(R)),flush=True)
q=sorted(R); g=lambda x:round(q[min(len(q)-1,int(len(q)*x))],1)
print(f"{N} turns, held {H:.0f} ms: round trip median {g(.5)} ms, 90% {g(.9)}, slowest 1% from {g(.99)}, worst {g(1)}; over 50 ms {sum(x>50 for x in R)}, over 100 ms {sum(x>100 for x in R)}, over 200 ms {sum(x>200 for x in R)}")
