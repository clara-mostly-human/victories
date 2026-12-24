#!/bin/bash
S=/Users/me/Projects/victris/scratch; cd $S/netmatch
while pgrep -x netmatch-3 > /dev/null; do sleep 1; done; sleep 6; exec ./p110.sh
