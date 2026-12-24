# exact.py FILE_WITH_GAME_IDS: one readable block for each game: both sides' hits, zone, pads, stays; ours first
import re,sys,json,subprocess
OUR=('spy-master','shock-trooper','quarter-master','foot-soldier','field-marshal')
S='/private/tmp/claude-501/s/780094771699/scratchpad/'
for m in dict.fromkeys(re.findall(r'g\d+_[0-9a-f]+',open(sys.argv[1]).read())):
    p=S+f'zonecount-replays/{m}.jsonl'
    subprocess.run(f'curl -sf -A "replay-collector/1.0" https://victrisarena.com/replays/{m}.jsonl.gz | gunzip > {p}',shell=True)
    x=json.loads(subprocess.run([S+'zonecount/target/release/zonecount',p],capture_output=True,text=True).stdout)
    i=0 if x['bots'][0] in OUR else 1; print(m,x['bots'][i],{None:'draw',i+1:'WIN'}.get(x['winner'],'LOSS'),'vs',x['bots'][1-i],'ticks',x['ticks'],'wrong hashes',x['wrong'])
    for k in (i,1-i): s=x['s'][k]; print('   ',x['bots'][k],'hp left',s['hp'],'taken',s['taken'],'zone',s['zone'],'healed',s['healed'],'pads h/p',s['hpads'],s['power'],'longest stay',s['longest_stay'])
