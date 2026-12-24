# guard.py MAX_SECONDS command...: runs the command, and ends it (with all it started) when a ladder game begins on this Mac or the time is up
import glob,os,signal,subprocess,sys,time
L=os.path.expanduser('~/Projects/victris/race/*/logs/foot-soldier/')
def hellos(): return sum(1 for f in glob.glob(L+'*.jsonl') for l in open(f) if '"t":"hello"' in l)
say=lambda *a: print(time.strftime('%H:%M:%S'),*a,flush=True)
n=hellos(); t=time.time(); p=subprocess.Popen(['caffeinate','-i']+sys.argv[2:],start_new_session=True)
while p.poll() is None:
    time.sleep(1); why='a game began' if hellos()>n else 'out of time' if time.time()-t>float(sys.argv[1]) else ''
    if why: os.killpg(p.pid,signal.SIGTERM); say(why+': ended'); p.wait(); sys.exit(1)
say('done, exit',p.returncode)
