"""pause-variants.py RUNNER_PID HHMMSS: at that time stops variants-run.sh and the version it runs (SIGSTOP, both my own).
pause-variants.py RUNNER_PID go: lets them go on (SIGCONT). Checks by name that the ids are still those programs."""
import os, signal, subprocess, sys, time

runner, when = int(sys.argv[1]), sys.argv[2]


def mine():
    rows = subprocess.run(["ps", "-Ao", "pid=,ppid=,stat=,command="], capture_output=True, text=True).stdout.splitlines()
    rows = [r.split(None, 3) for r in rows]
    top = [r for r in rows if int(r[0]) == runner and "variants-run.sh" in r[3]]
    return top + [r for r in rows if int(r[1]) == runner and "/core-variants/core" in r[3]] if top else []


if when != "go":
    while time.strftime("%H%M%S") < when:
        time.sleep(1)
for r in mine():
    os.kill(int(r[0]), signal.SIGCONT if when == "go" else signal.SIGSTOP)
time.sleep(0.5)
print(time.strftime("%H:%M:%S"), "go on" if when == "go" else "stopped")
for r in mine():
    print(r[0], r[2], r[3][-90:])
