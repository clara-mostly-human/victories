#!/bin/zsh
# agent.sh SCRIPT ENDFILE: runs SCRIPT by launchd as "Interactive", as the live bots are started, waits until the last line of ENDFILE is "done", and takes the job away again
S=/private/tmp/claude-502/s/540789133633/scratchpad/prio; L=local.victris.$(basename $1 .sh)
cat > $S/$L.plist <<P
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>Label</key><string>$L</string>
<key>ProgramArguments</key><array><string>/bin/zsh</string><string>$1</string></array>
<key>RunAtLoad</key><true/>
<key>ProcessType</key><string>Interactive</string>
</dict></plist>
P
[ -e $2 ] && mv $2 $2.before
launchctl bootstrap gui/$(id -u) $S/$L.plist
for i in $(seq 1200); do [ -e $2 ] && tail -1 $2 | grep -q "^done" && break; sleep 1; done
launchctl bootout gui/$(id -u)/$L
