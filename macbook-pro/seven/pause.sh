#!/bin/bash
S=/Users/me/Projects/victris/scratch/seven; touch $S/kit/kit8/jobs/stop; pkill -x grow3; sleep 2; pkill -x grow3; sleep 1; pgrep -x grow3 > /dev/null && echo "still running" || echo "paused"
