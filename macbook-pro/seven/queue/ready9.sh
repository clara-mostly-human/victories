#!/bin/bash
# ready9.sh: waits for the 66 sit9 jobs, checks that each position has its answer, and packs them (gzip, `# NAME` before each job's lines, at most 19.5 MB a file)
cd /Users/me/Projects/victris/scratch/seven/queue
while [ $(ls out9 | grep -c 'jsonl$') -lt 66 ]; do sleep 5; pgrep -f 'work9.sh' > /dev/null || break; done
date +%T; cat failed9 2>/dev/null; python3 -I - <<'P'
import gzip, json, os, time
t = time.strftime('%H%M'); parts = [[]]; size = 0; tot = miss = 0
for f in sorted(os.listdir('in9')):
    n = f[:-2]
    if not os.path.exists(f'out9/{n}.jsonl'): print('no answer', n); continue
    want = [json.loads(l)['g'] for l in open(f'in9/{f}')]; b = open(f'out9/{n}.jsonl').read(); got = {json.loads(l)['g'] for l in b.splitlines()}
    tot += len(want); miss += len(set(want) - got)
    z = gzip.compress(f'# {n}\n{b}'.encode(), 6)
    if size + len(z) > 19_500_000: parts.append([]); size = 0
    parts[-1].append(z); size += len(z)
for i, p in enumerate(parts):
    name = f'sent/m1max-queue-sit9-{t}{"abcdefgh"[i] if len(parts) > 1 else ""}.jsonl.gz'; open(name, 'wb').write(b''.join(p)); print(name, len(p), 'jobs', os.path.getsize(name), 'bytes')
print(tot, 'positions,', miss, 'without an answer')
P
