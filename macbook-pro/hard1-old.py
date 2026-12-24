# The fifth GPU solver at 5 ticks on the first 8 hard positions, one after another, so that the two-tick games can be told apart by
# position. 20 minutes in all: a position gets twice its even share of the time left, and is ended when that is over.
import json, os, re, subprocess, sys, time
S = '/Users/me/Projects/victris/scratch/gpu-solver/s5/gpu-solver-src-5/set'
os.chdir(S); os.makedirs('runs', exist_ok=True)
TOTAL, MANY = float(sys.argv[1]), int(sys.argv[2])
lines = open('hard5.txt').read().splitlines()[:MANY]
t0 = time.time()
for i, l in enumerate(lines):
    left = TOTAL - (time.time() - t0)
    if left < 20: print(f'{i + 1} {l}: not started, the time is over', flush=True); continue
    most = min(left, 2 * left / (MANY - i))
    n = f'runs/p{i + 1}'
    open(n + '.txt', 'w').write(l + '\n')
    if os.path.exists(n + '.jsonl'): os.remove(n + '.jsonl')
    cmd = ('../field-marshal/target-gpu/release/grow3 --list columns.txt --ticks %s.txt --ticks-order 1 --maxdist 6 --max 5 --bound 1 --slabs 0 '
           '--vs songbirdx_com --one-bits 23 --near-bits 23 --entries 6000000 --budget 1200 --mills 1 --mill-mem 6000 --mill-qos 0 '
           '--mill-solves 8 --out %s.jsonl' % (n, n)).split()
    with open(n + '.err', 'w') as err:
        p = subprocess.Popen(cmd, stdout=subprocess.DEVNULL, stderr=err, env={**os.environ, 'MILL_LOG': '1'})
        try: code = p.wait(most)
        except subprocess.TimeoutExpired: p.terminate(); p.wait(); code = 'ended by the clock'
    # (each line of the log tells of the 10 seconds before it)
    all_k, deep_k, last, gpu = 0, 0, 0, []
    for q in open(n + '.err'):
        m = re.match(r'\s*(\d+) s: gpu (\d+)%.*?, (\d+) k games of 2 ticks.*now \[([^\]]*)\]', q)
        if m:
            k, now = int(m[3]), [int(x) for x in m[4].split(',')]
            all_k += k; deep_k += k if now[5] else 0; last = int(m[1]); gpu.append(int(m[2]))
    total = next((json.loads(q)['mill'] for q in open(n + '.err') if q.startswith('{"mill"')), None)
    rows = []
    if os.path.exists(n + '.jsonl'):
        for q in open(n + '.jsonl'):
            rows = [(r['d'], r.get('worth'), round(r.get('secs', 0), 1)) for r in json.loads(q)['rows'] if r.get('d', 0) >= 3]
    print(f'{i + 1} {l}: {code}; two-tick games {total["duos"] if total else str(all_k) + " k by the log"} in all, {deep_k} k of them in 10 s with a 5-tick game open; '
          f'log to {last} s of {most:.0f}; GPU {sum(gpu) / max(len(gpu), 1):.0f}%; (ticks, worth, seconds) {rows}', flush=True)
print(f'{time.time() - t0:.0f} s in all')
