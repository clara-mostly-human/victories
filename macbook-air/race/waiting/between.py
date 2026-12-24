# between.py MAX command...: as soon as the game under way is over, the command, under guard.py (which ends it when a game begins)
import glob,json,os,subprocess,sys,time
L=os.path.expanduser('~/Projects/victris/race/*/logs/foot-soldier/')
def state():
    h=e=0
    for f in glob.glob(L+'*.jsonl'):
        for l in open(f):
            if '"t":"hello"' in l: h=max(h,json.loads(l)['ts'])
            elif '"final_tick"' in l: e=max(e,json.loads(l)['ts'])
    return h,e
while (lambda s: s[0]>s[1])(state()): time.sleep(1)
print(time.strftime('%H:%M:%S'),'the game is over',flush=True)
sys.exit(subprocess.call(['python3','-I',os.path.expanduser('~/Projects/victris/race/waiting/guard.py')]+sys.argv[1:]))
