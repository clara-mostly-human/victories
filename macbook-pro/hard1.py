# the queue calls this name for the GPU solver's slot: it now runs the sixth version's scripts (slot6.sh)
import subprocess, sys
sys.exit(subprocess.call(['/bin/bash', '/Users/me/Projects/victris/scratch/slot6.sh']))
