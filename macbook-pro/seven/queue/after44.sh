#!/bin/bash
# after44.sh: puts file 45's jobs into in/ as soon as all 16 of file 44 are taken (workers go by name, and 45's 5 hp jobs would come before 44's 12 hp ones)
cd /Users/me/Projects/victris/scratch/seven/queue
until [ $(ls -d claims/a--00setl05qa-* claims/a--00setl12qa-* 2>/dev/null | wc -l) -ge 16 ]; do sleep 5; done
mv later/a--00setl??qc-*.q in/; echo "$(date +%T) file 45 is in the queue" >> done.log
