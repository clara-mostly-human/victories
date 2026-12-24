import re
s=open('/Users/me/Projects/victris/movement/field-marshal/crates/movegpu/src/turn.metal').read()
i=s.index("kernel void turn_plan"); print(s[i-300:i+1500])
