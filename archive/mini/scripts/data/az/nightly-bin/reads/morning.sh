#!/bin/sh
# morning.sh: the 12:00Z read (coordinator 01:28Z), fleet store only; voided games and our own bots excluded.
cd /Volumes/Projects/victris; DB=data/fleet.db
FS=1797702636000; FM=1797703096000; T0=1797717464000; TQ=1797702299000
ms() { echo $(( $(date -u -j -f "%Y-%m-%d %H:%M:%S" "$1" +%s)*1000 )); }
SPY=$(ms "2026-12-20 01:27:49"); QM0=$(ms "2026-12-20 01:24:59"); QMEND=$(ms "2026-12-20 01:24:36"); ST=$(ms "2026-12-20 01:27:41")
base="m.result is not null and m.voided=0 and m.opponent_ours=0"
wld="count(*)||' '||sum(m.result='win')||'-'||sum(m.result='loss')||'-'||sum(m.result='draw')||' '||round(100.0*(sum(m.result='win')+0.5*sum(m.result='draw'))/count(*),1)||'% opp '||round(avg(l.rating))"
grp="case when m.opponent='songbirdx_com' then 'songbird' when m.opponent='sonbirdx_com_easy' then 'sb_easy' when m.opponent like 'cozy-%' then 'cozy' else 'other' end"
q() { sqlite3 $DB "select '$1','ALL',$wld from matches m left join ladder l on l.name=m.opponent where $base and $2 union all select '$1',m.map,$wld from matches m left join ladder l on l.name=m.opponent where $base and $2 group by m.map union all select '$1',$grp,$wld from matches m left join ladder l on l.name=m.opponent where $base and $2 group by 2;"; }
echo "== 1. since 01:27:49Z"; q spy-master "m.bot='spy-master' and m.ended_ms>=$SPY"; q quarter-master "m.bot='quarter-master' and m.ended_ms>=$SPY"
echo "== 2. 21:57:44Z to 01:24:36Z"; q quarter-master-old "m.bot='quarter-master' and m.ended_ms>=$T0 and m.ended_ms<$QMEND"; q spy-master-wide "m.bot='spy-master' and m.ended_ms>=$T0 and m.ended_ms<$QMEND"
echo "== 3. shock-trooper v8"; q shock-trooper "m.bot='shock-trooper' and m.version='v8'"
echo "== 4. live bots on wide nets"; q live "((m.bot='foot-soldier' and m.ended_ms>=$FS) or (m.bot='field-marshal' and m.ended_ms>=$FM))"
echo "== ladder"; sqlite3 $DB "select bot, version, rating, rd, games, datetime(updated_ms/1000,'unixepoch') from ladder_versions where (bot,version) in (values ('quarter-master','v7'),('spy-master','v7'),('shock-trooper','v8'),('foot-soldier','v29'),('field-marshal','v10'));"
