# left.py IN PART: takes the positions out of IN that PART has an answer for
import json, sys
have = {json.loads(l)['g'] for l in open(sys.argv[2])}
left = [l for l in open(sys.argv[1]) if json.loads(l)['g'] not in have]
open(sys.argv[1], 'w').writelines(left)
