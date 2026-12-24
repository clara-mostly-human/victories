"""turns.py OUT_FILE HOLD(HHMMSS or -) NETS THOUSANDS VERSION..: versions of the example core round by round in turns, so that all of
them meet the same load. A version is a number of core-variants, or NAME=PROGRAM:MORE:ARGUMENTS after the thousands. All are started at once; a version works only while it has the turn (the others are stopped by SIGSTOP), or
while all make their positions ready. Counts the core's cycles, which a stop does not touch; the nanoseconds it prints are worthless.
From HOLD on nothing runs until the file OUT_FILE.go exists."""
import os, re, signal, subprocess, sys, time

out, hold, nets, thousands = sys.argv[1:5]
names = sys.argv[5:]
V = "/private/tmp/claude-502/s/540789133633/scratchpad/core-variants/core"
ROUNDS, held = 8, False
log = open(out, "w")


def say(s):
    log.write(s + "\n")
    log.flush()


class Version:
    def __init__(self, name):
        name, _, how = name.partition("=")
        program, *more = how.split(":") if how else [V + name]
        self.name = name
        self.p = subprocess.Popen([program, nets, thousands, *more], stdout=subprocess.PIPE, text=True)

    def sig(self, s):
        if self.p.poll() is None:
            os.kill(self.p.pid, s)

    def until_round(self):
        """lets it work until it has printed a round, then stops it"""
        while True:
            line = self.p.stdout.readline()
            if not line:
                return None
            m = re.match(r"  (\S+), round (\d+): .* ([\d.]+) steps a line, ([\d.]+) walks a line; (\d+) cycles, (\d+) instructions a line; (\w+)", line)
            if m:
                self.sig(signal.SIGSTOP)
                return m


def wait_if_held(vs):
    global held
    if held or hold == "-" or time.strftime("%H%M%S") < hold:
        return
    held = True
    say(f"-- held from {time.strftime('%T')}")
    print("held", time.strftime("%T"), flush=True)
    while not os.path.exists(out + ".go"):
        time.sleep(1)
    say(f"-- goes on at {time.strftime('%T')}")


vs = [Version(n) for n in names]
try:
    say(f"{time.strftime('%F %T')} load {os.getloadavg()}")
    for map_no in range(3):
        # (each prints its round 0 when it is ready, and stops there)
        for v in vs:
            v.until_round()
        say(f"-- ready {time.strftime('%T')} load {os.getloadavg()}")
        for r in range(1, ROUNDS + 1):
            for k in range(len(vs)):
                wait_if_held(vs)
                v = vs[(k + r) % len(vs)]
                v.sig(signal.SIGCONT)
                m = v.until_round()
                say(f"v{v.name} {m[1]} {m[2]} steps {m[3]} walks {m[4]} cycles {m[5]} instructions {m[6]} tree {m[7]}")
        wait_if_held(vs)
        for v in vs:
            v.sig(signal.SIGCONT)
    say(f"-- end {time.strftime('%T')} load {os.getloadavg()}")
finally:
    for v in vs:
        v.sig(signal.SIGKILL)
        v.sig(signal.SIGCONT)
