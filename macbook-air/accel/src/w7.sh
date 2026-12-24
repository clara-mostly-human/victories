cd /Users/me/Projects/victris/accel; D=dump:/Users/me/Projects/victris/race/wavedump2:out/take/k5
for o in 64 157; do for m in GOES=3 GOES=3,AS_IT_IS=1; do echo "== $o $m"; mkdir -p out/raw; ONLY=$o OUT=out/raw MACROS=$m REPS=1 T=$D src/w5.sh | grep "from noth" | cut -c 90-400; python3 - <<'E'
import struct
v=struct.unpack('<2f',open('out/raw/worth.raw','rb').read(8)); print(v)
E
done; done
