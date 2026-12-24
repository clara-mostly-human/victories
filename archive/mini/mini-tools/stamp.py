import sys,time
for l in sys.stdin: print(f'{time.time():.2f} {l}',end='',flush=True)
