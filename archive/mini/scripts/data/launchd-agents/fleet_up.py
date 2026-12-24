#!/usr/bin/env python3
"""Run the Victris fleet without launchd.

macOS will not let launchd agents read the external drive the repo lives on, so this
does launchd's job from a process that can: it reads the com.victris.*.plist job
definitions kept next to it and runs each one with the same command, working folder,
environment and log file. KeepAlive jobs are restarted when they exit (after
ThrottleInterval, at least 5 s); StartInterval jobs are run every StartInterval seconds.

    start:  nohup python3 data/launchd-agents/fleet_up.py >> logs/fleet-up.log 2>&1 &
    stop:   kill $(cat data/run/fleet-up.pid)        (stops every job it started)
    status: tail logs/fleet-up.log
"""
import glob, os, plistlib, signal, subprocess, sys, time

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
PIDFILE = os.path.join(ROOT, "data", "run", "fleet-up.pid")

def log(msg):
    print(time.strftime("%Y-%m-%d %H:%M:%S"), msg, flush=True)

class Job:
    def __init__(self, path):
        with open(path, "rb") as f:
            p = plistlib.load(f)
        self.label = p["Label"]
        self.args = p["ProgramArguments"]
        self.cwd = p.get("WorkingDirectory", ROOT)
        self.env = {**os.environ, **p.get("EnvironmentVariables", {})}
        self.out = p.get("StandardOutPath")
        self.err = p.get("StandardErrorPath", self.out)
        self.keepalive = bool(p.get("KeepAlive", False))
        self.interval = p.get("StartInterval")
        self.throttle = max(5, int(p.get("ThrottleInterval", 10)))
        self.proc = None
        self.next_start = time.time()
        self.starts = 0

    def start(self):
        out = open(self.out, "ab") if self.out else subprocess.DEVNULL
        err = out if self.err == self.out else (open(self.err, "ab") if self.err else subprocess.DEVNULL)
        self.proc = subprocess.Popen(self.args, cwd=self.cwd, env=self.env, stdin=subprocess.DEVNULL,
                                     stdout=out, stderr=err, start_new_session=True)
        self.starts += 1
        log(f"started {self.label} pid {self.proc.pid}" + (f" (restart {self.starts - 1})" if self.starts > 1 else ""))

    def tick(self, now):
        if self.proc and self.proc.poll() is not None:
            log(f"{self.label} exited with {self.proc.returncode}")
            self.proc = None
            if self.interval:
                self.next_start = max(self.next_start, now)  # already scheduled
            elif self.keepalive:
                self.next_start = now + self.throttle
            else:
                self.next_start = float("inf")
        if self.proc is None and now >= self.next_start:
            if self.interval:
                self.next_start = now + self.interval
            self.start()

    def stop(self):
        if self.proc and self.proc.poll() is None:
            try:
                os.killpg(self.proc.pid, signal.SIGTERM)
            except ProcessLookupError:
                pass

def main():
    jobs = [Job(p) for p in sorted(glob.glob(os.path.join(HERE, "com.victris.*.plist")))]
    if not jobs:
        sys.exit("no com.victris.*.plist next to fleet_up.py")
    os.makedirs(os.path.dirname(PIDFILE), exist_ok=True)
    with open(PIDFILE, "w") as f:
        f.write(str(os.getpid()))
    log(f"fleet_up {os.getpid()} running {len(jobs)} jobs: " + ", ".join(j.label.split('.')[-1] for j in jobs))
    stopping = []
    def on_signal(sig, _):
        stopping.append(sig)
    signal.signal(signal.SIGTERM, on_signal)
    signal.signal(signal.SIGINT, on_signal)
    while not stopping:
        now = time.time()
        for j in jobs:
            try:
                j.tick(now)
            except Exception as e:  # a bad job must not take the others down
                log(f"{j.label}: could not start: {e}")
                j.proc, j.next_start = None, now + 60
        time.sleep(1)
    log("stopping all jobs")
    for j in jobs:
        j.stop()
    deadline = time.time() + 20
    while time.time() < deadline and any(j.proc and j.proc.poll() is None for j in jobs):
        time.sleep(0.5)
    for j in jobs:
        if j.proc and j.proc.poll() is None:
            os.killpg(j.proc.pid, signal.SIGKILL)
    os.remove(PIDFILE)
    log("stopped")

if __name__ == "__main__":
    main()
