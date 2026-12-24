import sys,re,json,subprocess
S='/private/tmp/claude-501/s/780094771699/scratchpad/'
for m in dict.fromkeys(re.findall(r'g\d+_[0-9a-f]+',open(sys.argv[1]).read())):
    d=json.loads(subprocess.run([S+'zonecount/target/release/frostcount',S+f'zonecount-replays/{m}.jsonl'],capture_output=True,text=True).stdout)
    for i in (0,1): a,b=d['s'][i]['seen'],d['s'][i]['blind']; print('  frost',d['bots'][i],'seen',a['thrown'],'hit',a['hit'],a['damage'],'hp; blind',b['thrown'],'hit',b['hit'],b['damage'],'hp')
