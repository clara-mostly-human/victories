#!/bin/zsh
# by-launch.sh PID: when that has ended, the same late-move test by turns: started from this shell, and by launchd as "Interactive", as the live bots are
R=/Users/me/Projects/victris/split; S=/private/tmp/claude-502/s/540789133633/scratchpad/prio; cd $R
while kill -0 $1 2>/dev/null; do sleep 2; done
one() { # TAG
  local L=local.victris.late.$1
  cat > $S/$L.plist <<P
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>Label</key><string>$L</string>
<key>ProgramArguments</key><array><string>/bin/zsh</string><string>$R/launch-one.sh</string><string>$1</string><string>100</string></array>
<key>RunAtLoad</key><true/>
<key>ProcessType</key><string>Interactive</string>
</dict></plist>
P
  launchctl bootstrap gui/$(id -u) $S/$L.plist
  for i in $(seq 160); do [ -e out/launch-$1.end ] && break; sleep 1; [ $i = 20 ] && ps -M $(pgrep -f "bin-late-at-34d1 .* $1" | tail -1) | cut -c1-80; done
  launchctl bootout gui/$(id -u)/$L
}
for r in $(seq ${ROUNDS:-3}); do for w in shell agent; do
  t=$w$r$2; echo "== $w round $r $(date +%T) load $(sysctl -n vm.loadavg)"
  if [ $w = shell ]; then ./launch-one.sh $t 100; else one $t; fi
  cat out/launch-$t-prio.tmp out/launch-$t-1.tmp out/launch-$t-2.tmp
done; done > out/launch$2.txt 2>&1
echo done >> out/launch$2.txt
