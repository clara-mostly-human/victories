#!/usr/bin/env python3
"""The Air's side of the link: waits for the mini and hands the connection to the bot's brain.

    python3 -I brain_server.py --allow <the mini's address> [--port 8795] [--log-dir DIR] [-- <marshal> <its arguments>]

It takes connections from the one allowed address only. The first line of a connection says
what it is for:

    {"link":"echo"}   answers every {"tick":N,"hold_ms":H,...} after H ms, to measure the network
    {"link":"play"}   starts the command after `--` with the connection as its input and output,
                      so nothing sits between the mini and the brain; the brain ends with the
                      connection. A new "play" ends the one before it.

The command comes from this command line only, never from the network. No token and no login
is needed here or sent here: the frames are the ladder's observations and the turns.
"""
import argparse, json, os, signal, socket, subprocess, sys, threading, time

def say(*a): print(time.strftime("%Y-%m-%d %H:%M:%S"), *a, flush=True)

def first_line(c):
    c.settimeout(10); b = b""
    while not b.endswith(b"\n") and len(b) < 4096:       # byte by byte: what follows belongs to the brain
        x = c.recv(1)
        if not x: return None
        b += x
    c.settimeout(None)
    return json.loads(b)

def echo(c):
    f = c.makefile("rb")
    for line in f:
        t = time.monotonic(); d = json.loads(line); h = d.get("hold_ms", 0) / 1000
        if h > 0: time.sleep(h)
        c.sendall((json.dumps({"tick": d.get("tick"), "held_ms": (time.monotonic() - t) * 1000}) + "\n").encode())

class Brain:
    def __init__(self, cmd, log_dir): self.cmd, self.log_dir, self.p, self.lock = cmd, log_dir, None, threading.Lock()
    def start(self, c):
        with self.lock:
            self.stop()
            os.makedirs(self.log_dir, exist_ok=True)
            with open(os.path.join(self.log_dir, "run.log"), "ab") as err:
                self.p = subprocess.Popen(self.cmd, stdin=c.fileno(), stdout=c.fileno(), stderr=err)
            say("brain started, pid", self.p.pid)
        return self.p
    def stop(self):
        if self.p and self.p.poll() is None:
            self.p.terminate()
            try: self.p.wait(5)
            except subprocess.TimeoutExpired: self.p.kill(); self.p.wait()

def serve(c, addr, brain):
    try:
        c.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1); c.setsockopt(socket.SOL_SOCKET, socket.SO_KEEPALIVE, 1)
        if hasattr(socket, "TCP_KEEPALIVE"): c.setsockopt(socket.IPPROTO_TCP, socket.TCP_KEEPALIVE, 10)
        want = (first_line(c) or {}).get("link")
        say(addr[0], "asks for", want)
        if want == "echo": echo(c)
        elif want == "play" and brain.cmd:
            p = brain.start(c); c.close()                # the brain holds the connection now
            say("brain", p.pid, "ended with", p.wait())
    except (OSError, ValueError) as e: say("connection ended:", e)
    finally: c.close()

def main():
    a = sys.argv[1:]; cmd = a[a.index("--") + 1:] if "--" in a else []; a = a[:a.index("--")] if "--" in a else a
    q = argparse.ArgumentParser(); q.add_argument("--allow", required=True); q.add_argument("--port", type=int, default=8795); q.add_argument("--log-dir", default="logs/brain")
    o = q.parse_args(a); brain = Brain(cmd, o.log_dir)
    signal.signal(signal.SIGTERM, lambda *_: sys.exit(0))
    s = socket.create_server(("0.0.0.0", o.port), backlog=4)
    say("listening on", o.port, "for", o.allow, "brain:", cmd or "none (echo only)")
    try:
        while True:
            c, addr = s.accept()
            if addr[0] != o.allow: say("refused", addr[0]); c.close(); continue
            threading.Thread(target=serve, args=(c, addr, brain), daemon=True).start()
    finally: brain.stop()

if __name__ == "__main__": main()
