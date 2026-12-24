import sys,re,json,subprocess
S='/private/tmp/claude-501/s/780094771699/scratchpad/'
for m in dict.fromkeys(re.findall(r'g\d+_[0-9a-f]+',open(sys.argv[1]).read())):
    d=json.loads(subprocess.run([S+'zonecount/target/release/guncount',S+f'zonecount-replays/{m}.jsonl'],capture_output=True,text=True).stdout)
    print('  hidden ticks',d['hidden'],'wrong',d['wrong'])
    for i in (0,1): a,b=d['s'][i]['seen'],d['s'][i]['blind']; print('  gun',d['bots'][i],'seen',a['fired'],'hit',a['hit'],a['damage'],'hp; hidden',b['fired'],'hit',b['hit'],b['damage'],'hp, off a wall',b['off_wall'])
