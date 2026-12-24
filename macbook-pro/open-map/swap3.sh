#!/bin/zsh
# when the run under way has ended: go on with fill3.sh
cd "$(dirname "$0")"
while pgrep -f 'fill2[.]sh' > /dev/null; do sleep 2; done
rm -f stop
exec ./fill3.sh 50 >> fill.out 2>&1
