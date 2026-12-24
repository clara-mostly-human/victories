# split.py FILE.store.log.gz: the same records in parts of at most 900,000, each a store log of its own (the shared folder takes files up to 20 MB)
import gzip, sys
p = sys.argv[1]; d = gzip.open(p).read(); h, d = d[:16], d[16:]; assert h[:8] == b'VSTORE01' and len(d) % 36 == 0
n = len(d) // 36; k = -(-n // 900000); each = -(-n // k)
for i in range(k):
    q = p.replace('.store.log.gz', '-%s.store.log.gz' % 'abcdefgh'[i]); r = d[36 * each * i:36 * each * (i + 1)]
    gzip.open(q, 'wb', 6).write(h + r); print(q, len(r) // 36)
