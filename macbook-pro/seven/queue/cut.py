# cut.py FILE...: the jobs of m1max-queue-N.q, each into in/NAME.q (whole at once, so that no waiting worker takes half a file)
import os, re, sys
n, into = 0, os.environ.get('INTO', 'in')
def put(name, ls):
    global n
    if name: open(f'list/part-{os.getpid()}', 'w').writelines(ls); os.replace(f'list/part-{os.getpid()}', f'{into}/{name}.q'); n += 1
for p in sys.argv[1:]:
    name, ls = None, []
    for l in open(p):
        if l.startswith('# '):
            put(name, ls); name, ls = l[2:].strip(), []; assert re.fullmatch(r'a--00set[a-z0-9]+-\d+', name), name
        else: ls.append(l)
    put(name, ls)
print(n, 'jobs')
