# the case 0.75,0.12 is the same as 0.25,0.12: stop it as soon as it begins, the list goes on
for i in $(seq 1 600); do if pgrep -f "onepass24 .*--missing 0.75,0.12" > /dev/null; then pkill -f "onepass24 .*--missing 0.75,0.12"; break; fi; sleep 1; done
