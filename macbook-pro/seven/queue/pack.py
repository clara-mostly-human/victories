# pack.py: the finished jobs that were not sent yet, into sent/m1max-queue-HHMM.jsonl (a line `# NAME`, then the job's answers), at most 19.5 MB a file; `packed` names those done
import json, os, time
done = set(open('packed').read().split()) if os.path.exists('packed') else set()
new = sorted(f[:-6] for f in os.listdir('out') if f.endswith('.jsonl') and f[:-6] not in done)
parts, size = [[]], 0
for n in new:
    q = open(f'in/{n}.q').read(); a = q.count('\n') - 1; b = open(f'out/{n}.jsonl').read()
    c = json.loads(b.splitlines()[-1])['placements'] if q.startswith('setup4 ') else b.count('\n'); assert a == c, (n, a, c)
    if size + len(b) > 19_500_000: parts.append([]); size = 0
    parts[-1].append((n, b)); size += len(b) + 30
t = time.time()
for i, p in enumerate(parts):
    if not p: continue
    name = 'sent/m1max-queue-' + time.strftime('%H%M', time.localtime(t + 60 * i)) + '.jsonl'; assert not os.path.exists(name), name
    with open(name, 'w') as o:
        for n, b in p: o.write(f'# {n}\n{b}')
    with open('packed', 'a') as o: o.writelines(n + '\n' for n, _ in p)
    print(name, len(p), 'jobs', os.path.getsize(name), 'bytes', p[0][0], 'to', p[-1][0])
