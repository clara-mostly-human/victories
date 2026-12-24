# trickle.py ADDRESS PORT EVERY_MS SECONDS: small frames back and forth all the time, so that neither Mac's Wi-Fi dozes off
import socket,sys,time,threading
c=socket.create_connection((sys.argv[1],int(sys.argv[2])),10); c.setsockopt(socket.IPPROTO_TCP,socket.TCP_NODELAY,1); c.sendall(b'{"link":"echo"}\n')
threading.Thread(target=lambda:[None for _ in iter(lambda:c.recv(4096),b'')],daemon=True).start()
end=time.time()+float(sys.argv[4])
while time.time()<end: c.sendall(b'{"tick":0}\n'); time.sleep(float(sys.argv[3])/1000)
