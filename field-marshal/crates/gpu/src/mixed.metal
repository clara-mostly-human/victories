// ---------------------------------------------------------------- last ticks without a sure turn
//
// Neither side can do as well knowing nothing as when it answers: the worth is that of a mix.
// Few turns are ever in one, so the game is grown as the CPU grows its own: the turns in play
// are solved, each side adds its best answer, until neither has a better one. There is no f64
// here: numbers are pairs of floats (about 48 bits), the worth goes out as an f64.

struct dd {
    float h, l;
};
inline dd dd_of(float a) { return dd{a, 0}; }
inline dd dd_two(float a, float b) {
    float s = a + b, t = s - a;
    return dd{s, (a - (s - t)) + (b - t)};
}
inline dd dd_fast(float a, float b) {
    float s = a + b;
    return dd{s, b - (s - a)};
}
inline dd dd_add(dd a, dd b) {
    dd s = dd_two(a.h, b.h), t = dd_two(a.l, b.l);
    s = dd_fast(s.h, s.l + t.h);
    return dd_fast(s.h, s.l + t.l);
}
inline dd dd_neg(dd a) { return dd{-a.h, -a.l}; }
inline dd dd_mul(dd a, dd b) {
    float p = a.h * b.h, e = fma(a.h, b.h, -p);
    return dd_fast(p, e + (a.h * b.l + a.l * b.h));
}
inline dd dd_div(dd a, dd b) {
    float q = a.h / b.h;
    dd r = dd_add(a, dd_neg(dd_mul(dd_of(q), b)));
    float q2 = r.h / b.h;
    r = dd_add(r, dd_neg(dd_mul(dd_of(q2), b)));
    float q3 = r.h / b.h;
    return dd_add(dd_fast(q, q2), dd_of(q3));
}
inline bool dd_lt(dd a, dd b) { return a.h < b.h || (a.h == b.h && a.l < b.l); }

// As an f64's bits: |a| under 512, to 2^-50.
inline ulong dd_bits(dd a) {
    long v = (long)(a.h * 0x1p50f) + (long)(a.l * 0x1p50f);
    if (v == 0) return 0;
    ulong s = v < 0 ? 1UL << 63 : 0, m = (ulong)(v < 0 ? -v : v);
    int up = 63 - (int)clz(m);
    if (up > 52) {
        int k = up - 52;
        m = (m + (1UL << (k - 1))) >> k;
        if (m >> 53) {
            m >>= 1;
            up++;
        }
    } else {
        m <<= 52 - up;
    }
    return s | (ulong)(1023 + up - 50) << 52 | (m & 0xFFFFFFFFFFFFFUL);
}
inline dd dd_from(ulong b) {
    int e = (int)((b >> 52) & 2047);
    if (e == 0) return dd{0, 0};
    // (its 53 bits in two halves)
    ulong m = (b & 0xFFFFFFFFFFFFFUL) | 1UL << 52;
    float hi = ldexp((float)(uint)(m >> 29), e - 1023 - 23), lo = ldexp((float)(uint)((m >> 5) & 0xFFFFFF), e - 1023 - 47);
    dd r = dd_fast(hi, lo);
    return (b >> 63) ? dd_neg(r) : r;
}

constant int MK = 24;

// The two kinds of numbers a game is solved in: pairs, for its worth, and plain floats, to find
// which turns are in play.
inline float hi(dd a) { return a.h; }
inline float hi(float a) { return a; }
inline float add(float a, float b) { return a + b; }
inline dd add(dd a, dd b) { return dd_add(a, b); }
inline float mul(float a, float b) { return a * b; }
inline dd mul(dd a, dd b) { return dd_mul(a, b); }
inline float div(float a, float b) { return a / b; }
inline dd div(dd a, dd b) { return dd_div(a, b); }
inline float neg(float a) { return -a; }
inline dd neg(dd a) { return dd_neg(a); }
inline bool less(float a, float b) { return a < b; }
inline bool less(dd a, dd b) { return dd_lt(a, b); }
template <typename N> inline N num(float a);
template <> inline float num<float>(float a) { return a; }
template <> inline dd num<dd>(float a) { return dd_of(a); }
// what is as good as nothing in the table, and how far an answer may be out
template <typename N> struct Near0;
template <> struct Near0<float> {
    static constexpr constant float zero = 2e-5f, tie = 1e-6f, odds = 1e-3f, out = 1e-2f;
};
template <> struct Near0<dd> {
    static constexpr constant float zero = 1e-9f, tie = 1e-12f, odds = 1e-9f, out = 1e-7f;
};

// The 32 lanes of a group work on one game together. The lane with the most: its `at` (NONE32:
// no lane has any).
inline uint most(float v, uint at, bool any) {
    float h = simd_max(any ? v : -INFINITY);
    return simd_min(any && v == h ? at : NONE32);
}
inline uint most(dd v, uint at, bool any) {
    float h = simd_max(any ? v.h : -INFINITY);
    any = any && v.h == h;
    float l = simd_max(any ? v.l : -INFINITY);
    return simd_min(any && v.l == l ? at : NONE32);
}
inline float from_lane(float v, uint l) { return simd_shuffle(v, (ushort)l); }
inline dd from_lane(dd v, uint l) { return dd{simd_shuffle(v.h, (ushort)l), simd_shuffle(v.l, (ushort)l)}; }

// The room a group works in.
template <int K, typename N> struct Room {
    N m[K * K];
    N t[(K + 1) * (2 * K + 1)];
    N col[K + 1];
};
inline void all_see() { threadgroup_barrier(mem_flags::mem_threadgroup); }

// The game `w.m` of a rows and b columns: what it is worth and both sides' odds, the same in
// every lane. False: no answer that holds (to 1e-7, in pairs).
template <int K, typename N>
[[clang::noinline]] bool small_game(threadgroup Room<K, N>& r, int a, int b, thread N& v, thread N* x, thread N* y, uint lane, thread int* kept = nullptr) {
    threadgroup N* m = r.m;
    threadgroup N* t = r.t;
    if (a == 1 || b == 1) {
        // (one side has one turn in play, so the entries are the other's)
        int n = a * b, at = 0;
        for (int i = 1; i < n; i++) {
            if (a == 1 ? less(m[i], m[at]) : less(m[at], m[i])) at = i;
        }
        for (int i = 0; i < a; i++) x[i] = num<N>(a == 1 || i == at ? 1 : 0);
        for (int j = 0; j < b; j++) y[j] = num<N>(b == 1 || j == at ? 1 : 0);
        v = m[at];
        return true;
    }
    const int W = 2 * K + 1;
    int basis[K], w = a + b + 1;
    N mn = m[0];
    for (int i = (int)lane; i < a * b; i += 32) {
        if (less(m[i], mn)) mn = m[i];
    }
    mn = neg(from_lane(neg(mn), most(neg(mn), lane, true)));
    N shift = add(num<N>(1), neg(mn));
    for (int i = 0; i < a; i++) {
        for (int j = (int)lane; j < w; j += 32) t[i * W + j] = j < b ? add(m[i * b + j], shift) : num<N>(j == w - 1 || j - b == i ? 1 : 0);
        basis[i] = b + i;
    }
    for (int j = (int)lane; j < w; j += 32) t[a * W + j] = num<N>(j < b ? -1 : 0);
    all_see();
    int go = 0;
    for (; go < 200; go++) {
        // (the steepest column first; the first one once that has gone on for long)
        float best = -Near0<N>::zero;
        uint mine = NONE32;
        for (int j = (int)lane; j < w - 1; j += 32) {
            float c = hi(t[a * W + j]);
            if (c < best && (go <= 60 || mine == NONE32)) {
                mine = (uint)j;
                best = c;
            }
        }
        uint en = go > 60 ? simd_min(mine) : most(-best, mine, mine != NONE32);
        if (en == NONE32) break;
        N q = num<N>(0);
        bool can = (int)lane < a && hi(t[lane * W + en]) > Near0<N>::zero;
        if (can) {
            N rhs = t[lane * W + w - 1];
            if (hi(rhs) < 0) rhs = num<N>(0);
            q = div(rhs, t[lane * W + en]);
        }
        uint least = most(neg(q), lane, can);
        if (least == NONE32) return false;
        // (of those that are as good, the one that came first)
        can = can && hi(add(q, neg(from_lane(q, least)))) <= Near0<N>::tie;
        uint first = simd_min(can ? (uint)basis[lane < (uint)K ? lane : 0] : NONE32);
        uint lv = simd_min(can && (uint)basis[lane < (uint)K ? lane : 0] == first ? lane : NONE32);
        if ((int)lane < a) r.col[lane] = t[lane * W + en];
        // (with 32 rows the last one has no lane of its own)
        if (lane == 0) r.col[a] = t[a * W + en];
        all_see();
        N p = r.col[lv];
        for (int j = (int)lane; j < w; j += 32) {
            N c = (uint)j == en ? num<N>(1) : div(t[lv * W + j], p);
            t[lv * W + j] = c;
            for (int i = 0; i <= a; i++) {
                if (i == (int)lv) continue;
                t[i * W + j] = (uint)j == en ? num<N>(0) : add(t[i * W + j], neg(mul(r.col[i], c)));
            }
        }
        all_see();
        basis[lv] = (int)en;
    }
    if (go == 200) return false;
    if (kept) {
        for (int i = 0; i < a; i++) kept[i] = basis[i];
    }
    N one = div(num<N>(1), t[a * W + w - 1]);
    for (int j = 0; j < b; j++) y[j] = num<N>(0);
    for (int i = 0; i < a; i++) {
        if (basis[i] < b) y[basis[i]] = mul(t[i * W + w - 1], one);
        x[i] = mul(t[a * W + b + i], one);
        if (hi(x[i]) < 0) x[i] = num<N>(0);
    }
    for (int j = 0; j < b; j++) {
        if (hi(y[j]) < 0) y[j] = num<N>(0);
    }
    v = add(one, neg(shift));
    // our mix must hold the worth against every column, and theirs give no row more
    N sx = num<N>(-1), sy = num<N>(-1);
    for (int i = 0; i < a; i++) sx = add(sx, x[i]);
    for (int j = 0; j < b; j++) sy = add(sy, y[j]);
    // (put so that what is no number is bad)
    bool bad = !(fabs(hi(sx)) <= Near0<N>::odds) || !(fabs(hi(sy)) <= Near0<N>::odds);
    if ((int)lane < b) {
        N s = neg(v);
        for (int i = 0; i < a; i++) s = add(s, mul(x[i], m[i * b + (int)lane]));
        bad = bad || !(hi(s) >= -Near0<N>::out);
    }
    if ((int)lane < a) {
        N s = neg(v);
        for (int j = 0; j < b; j++) s = add(s, mul(y[j], m[(int)lane * b + j]));
        bad = bad || !(hi(s) <= Near0<N>::out);
    }
    return !simd_any(bad);
}

inline dd dd_mulf(dd a, float b) {
    float p = a.h * b, e = fma(a.h, b, -p);
    return dd_fast(p, e + a.l * b);
}

// The same game in pairs, from what `small_game` left of it in floats: which turns are played is known then, and
// the inverse of their part of the game to some 1e-5, so each round that puts right what is left over makes the
// error that much smaller. False: that does not hold, and it has to be solved in pairs.
template <int K>
[[clang::noinline]] bool put_right(threadgroup Room<K, float>& r, int a, int b, thread const int* basis, thread dd& v, thread dd* x, thread dd* y, uint lane) {
    const int W = 2 * K + 1;
    int w = a + b + 1;
    float mn = r.m[0];
    for (int i = (int)lane; i < a * b; i += 32) mn = min(mn, r.m[i]);
    float shift = 1 - simd_min(mn);
    // (theirs by the places of `basis`, ours by turn, before they are made to sum to one)
    dd z[K], p[K];
    for (int i = 0; i < a; i++) {
        z[i] = dd_of(r.t[i * W + w - 1]);
        p[i] = dd_of(r.t[a * W + b + i]);
    }
    bool in = (int)lane < a;
    int own = in ? basis[lane < (uint)K ? lane : 0] : 0;
    for (int go = 0; go < 4; go++) {
        dd rz = dd_of(1), rp = dd_of(own < b ? 1 : 0);
        for (int i = 0; i < a; i++) {
            if (!in) continue;
            float e = basis[i] < b ? r.m[(int)lane * b + basis[i]] + shift : basis[i] - b == (int)lane ? 1 : 0;
            float f = own < b ? r.m[i * b + own] + shift : own - b == i ? 1 : 0;
            rz = dd_add(rz, dd_mulf(z[i], -e));
            rp = dd_add(rp, dd_mulf(p[i], -f));
        }
        float left = simd_max(in ? max(fabs(rz.h), fabs(rp.h)) : 0);
        if (!(left < 1e-2f)) return false;
        if (left < 1e-12f) break;
        float dz = 0, dp = 0;
        for (int c = 0; c < a; c++) {
            float qz = simd_shuffle(rz.h, (ushort)c), qp = simd_shuffle(rp.h, (ushort)c);
            if (!in) continue;
            dz += r.t[(int)lane * W + b + c] * qz;
            dp += r.t[c * W + b + (int)lane] * qp;
        }
        for (int i = 0; i < a; i++) {
            z[i] = dd_add(z[i], dd_of(simd_shuffle(dz, (ushort)i)));
            p[i] = dd_add(p[i], dd_of(simd_shuffle(dp, (ushort)i)));
        }
    }
    dd sum = dd_of(0);
    for (int i = 0; i < a; i++) {
        if (basis[i] < b) sum = dd_add(sum, z[i]);
    }
    dd one = dd_div(dd_of(1), sum);
    bool bad = false;
    for (int j = 0; j < b; j++) y[j] = dd_of(0);
    for (int i = 0; i < a; i++) {
        bad = bad || !(z[i].h >= -1e-7f) || !(p[i].h >= -1e-7f);
        if (basis[i] < b && z[i].h > 0) y[basis[i]] = dd_mul(z[i], one);
        x[i] = p[i].h > 0 ? dd_mul(p[i], one) : dd_of(0);
    }
    v = dd_add(one, dd_of(-shift));
    // (held against every turn in play, as in `small_game`)
    dd sx = dd_of(-1), sy = dd_of(-1);
    for (int i = 0; i < a; i++) sx = dd_add(sx, x[i]);
    for (int j = 0; j < b; j++) sy = dd_add(sy, y[j]);
    bad = bad || !(fabs(sx.h) <= Near0<dd>::odds) || !(fabs(sy.h) <= Near0<dd>::odds);
    if ((int)lane < b) {
        dd s = dd_neg(v);
        for (int i = 0; i < a; i++) s = dd_add(s, dd_mulf(x[i], r.m[i * b + (int)lane]));
        bad = bad || !(s.h >= -Near0<dd>::out);
    }
    if ((int)lane < a) {
        dd s = dd_neg(v);
        for (int j = 0; j < b; j++) s = dd_add(s, dd_mulf(y[j], r.m[(int)lane * b + j]));
        bad = bad || !(s.h <= Near0<dd>::out);
    }
    return !simd_any(bad);
}
// (in floats there is nothing to begin with)
template <int K>
inline bool begun(threadgroup Room<K, float>& r, int a, int b, thread const int* basis, thread float& v, thread float* x, thread float* y, uint lane) { return false; }
template <int K>
inline bool begun(threadgroup Room<K, dd>& r, int a, int b, thread const int* basis, thread dd& v, thread dd* x, thread dd* y, uint lane) {
    return a > 1 && b > 1 && put_right<K>(reinterpret_cast<threadgroup Room<K, float>&>(r), a, b, basis, v, x, y, lane);
}

kernel void mixed_groups(device Trip& n [[buffer(26)]], uint gid [[thread_position_in_grid]]) {
    // (a group for each)
    n.g_mixed[0] = atomic_load_explicit(&n.n_mixed, memory_order_relaxed);
    n.g_mixed[1] = 1;
    n.g_mixed[2] = 1;
}

// A last tick on its stand, for the lanes of a group. `val`: for every pair of bodies the hp of both
// after the tick, each without a hit of this tick's shots and with it (ours, theirs).
struct Last {
    thread const Over& o;
    threadgroup const uchar4* val;
    device const GBody* bodies[2];
    device const GTurn* turns[2];
    uint nt[2];
};

// The turns in play: whom each one's shot hits, and its body.
template <int K> struct Play {
    uint hit[2][K];
    uchar body[2][K];
};
// What a scan of a side's turns works in.
template <int K, typename N> struct Scan {
    N base[BN];
    N plus[BN * K];
};

// (no body from 32 on is one that can be hit)
inline bool hits(uint mask, uint b) { return b < 32 && ((mask >> b) & 1) != 0; }

// Our lead after turns in play `i` of ours and `j` of theirs.
template <int K>
inline int play_gain(thread const Last& l, threadgroup const Play<K>& p, int i, int j) {
    uint a = p.body[0][i], b = p.body[1][j];
    uchar4 v = l.val[a * l.o.nb[1] + b];
    return worth_of(hits(p.hit[1][j], a) ? v.y : v.x, l.o.win) - worth_of(hits(p.hit[0][i], b) ? v.w : v.z, l.o.win);
}

// The tiles a mix of side `z` (turns in play, `odds`) is on, as `tiles_put` has them, where a hit there could give
// the other side more than `most`: against each of its bodies the mix comes to so much, what is left up to `most`
// covers a hit against some of the turns, and for the others the tile counts. (All lanes.)
template <int K>
inline uint tiles_mixed(thread const Last& l, threadgroup const Play<K>& p, uint z, thread const float* odds, int k, float most, uint lane) {
    uint m = 0;
    for (uint a = lane; a < l.o.nb[1 - z]; a += 32) {
        float s = 0;
        for (int go = 0; go < 2; go++) {
            float left = most - s;
            for (int j = 0; j < k; j++) {
                if (odds[j] <= 0) continue;
                uint b = p.body[z][j], at = z == 0 ? b * l.o.nb[1] + a : a * l.o.nb[1] + b;
                uchar4 v = l.val[at];
                if (z == 1) v = v.zwxy;
                // (`v`: this side's, and then the other's)
                int me = v.x;
                if (go == 0) {
                    s += odds[j] * (float)(worth_of(hits(p.hit[z][j], a) ? v.w : v.z, l.o.win) - worth_of(me, l.o.win));
                    continue;
                }
                uint2 e = l.o.ends[at];
                uint mine = z == 0 ? e.x : e.y, other = z == 0 ? e.y : e.x;
                if ((mine & E_DASH) != 0) continue;
                float more = odds[j] * (float)(worth_of(me, l.o.win) - worth_of(me - l.o.more[(other & E_POWER) != 0 ? 1 : 0], l.o.win));
                if (more <= left) {
                    left -= more;
                } else {
                    int2 to = went_to(mine);
                    m |= tiles_put(to.x, to.y);
                }
            }
        }
    }
    return simd_or(m);
}

template <int K>
inline void in_play(thread const Last& l, threadgroup Play<K>& p, int z, int at, uint turn) {
    GTurn t = l.turns[z][turn];
    p.hit[z][at] = t.shot < 0 ? 0 : mask_of(t);
    p.body[z][at] = (uchar)t.body;
}

// Grows the game from the turns in play until neither side has a turn that does better by
// `gap`: 0 done, 1 a small game failed, 2 there are too many turns, 3 it goes on for too long.
template <int K, typename N>
inline int grow(thread const Last& l, threadgroup Room<K, N>& w, threadgroup Scan<K, N>& w2, threadgroup Play<K>& p, thread uint (&on)[2][K], thread int* k, thread N& v, float gap, thread float (&odds)[2][K], thread int* basis, bool known, uint lane) {
    N x[K], y[K];
    for (int go = 0; go < 2 * K + 20; go++) {
        if (go > 0 || !known || !begun<K>(w, k[0], k[1], basis, v, x, y, lane)) {
            for (int c = (int)lane; c < k[0] * k[1]; c += 32) w.m[c] = num<N>(play_gain<K>(l, p, c / k[1], c % k[1]));
            all_see();
            if (!small_game<K>(w, k[0], k[1], v, x, y, lane, basis)) return 1;
        }
        bool more = false, full = false;
        int had[2] = {k[0], k[1]};
        for (int z = 0; z < 2; z++) {
            // (ours: the most over their mix; theirs: the least over ours)
            int in_mix[K], c = 0;
            for (int j = 0; j < had[1 - z]; j++) {
                if (hi(z == 0 ? y[j] : x[j]) > (gap > 1e-3f ? 1e-6f : 1e-12f)) in_mix[c++] = j;
            }
            // What each body comes to against their mix with no shot of its own, and what a shot
            // adds that hits the body of one of their turns: a side has many turns, but few
            // bodies, and all of a pair that a shot does not change is worked out once.
            for (uint a = lane; a < l.o.nb[z]; a += 32) {
                N s = num<N>(0);
                for (int e = 0; e < c; e++) {
                    int j = in_mix[e];
                    N much = z == 0 ? y[j] : x[j];
                    uint b = p.body[1 - z][j];
                    uchar4 u = l.val[z == 0 ? a * l.o.nb[1] + b : b * l.o.nb[1] + a];
                    if (z == 1) u = u.zwxy;
                    int left = worth_of(u.z, l.o.win);
                    s = add(s, mul(much, num<N>(worth_of(hits(p.hit[1 - z][j], a) ? u.y : u.x, l.o.win) - left)));
                    w2.plus[a * K + e] = mul(much, num<N>(left - worth_of(u.w, l.o.win)));
                }
                w2.base[a] = s;
            }
            all_see();
            N best = add(z == 0 ? v : neg(v), num<N>(gap));
            uint put = NONE32;
            for (uint i = lane; i < l.nt[z]; i += 32) {
                GTurn t = l.turns[z][i];
                uint a = t.body, hit = t.shot < 0 ? 0 : mask_of(t);
                N s = w2.base[a];
                for (int e = 0; e < c && hit != 0; e++) {
                    if (hits(hit, p.body[1 - z][in_mix[e]])) s = add(s, w2.plus[a * K + e]);
                }
                if (!less(best, s)) continue;
                bool in = false;
                for (int j = 0; j < had[z]; j++) in |= on[z][j] == i;
                if (in) continue;
                best = s;
                put = i;
            }
            put = most(best, put, put != NONE32);
            if (put == NONE32) continue;
            more = true;
            if (k[z] == K) {
                full = true;
            } else {
                if (lane == 0) in_play<K>(l, p, z, k[z], put);
                on[z][k[z]++] = put;
            }
        }
        if (full) return 2;
        if (!more) {
            // (how often each turn is played)
            for (int z = 0; z < 2; z++) {
                for (int j = 0; j < K; j++) odds[z][j] = j < had[z] ? hi(z == 0 ? x[j] : y[j]) : 0;
            }
            return 0;
        }
        all_see();
    }
    return 3;
}

// All that a group has room for.
template <int K> struct MixRoom {
    uchar4 val[BN * BN];
    Room<K, dd> exact;
    Scan<K, dd> scan;  // (and before that the shots in the air: `lay_over`)
    Play<K> play;
};

// Game `q` with room for K turns a side in play; false: that is too little.
template <int K>
inline bool mixed_one(threadgroup MixRoom<K>& w, GMixed q, uint lane,
                      constant GRules* worlds,
                      device const uchar* walls,
                      device const uchar* los,
                      device const GState* states,
                      device const GWay* ways,
                      device const GBody* bodies,
                      device const GTurn* turns,
                      device const uint2* ends,
                      device const GStand* stands,
                      device const GNode* nodes,
                      device const ulong* keys,
                      device const GLine* lines,
                      device const uint* cell_line,
                      device const uint* lim,
                      device const uint* game_miss,
                      device ulong4* last_table,
                      device GMiss* misses) {
    uint m = game_miss[q.game];
    device GMiss& r = misses[m];
    GStand s;
    if (!stand_find(stands, STAND_MASK, keys[q.game], s)) return true;
    uint world_x = nodes[lines[cell_line[r.cell]].node].world_x, x = (world_x >> 8) & 1;
    constant GRules& R = worlds[world_x & 127];
    Over o;
    o.ends = ends + ((uint)s.a - 1);
    o.nb[0] = (uint)(s.a >> 32) & 255;
    o.nb[1] = (uint)(s.a >> 40) & 255;
    threadgroup uchar2* map = reinterpret_cast<threadgroup uchar2*>(&w.scan);
    static_assert(sizeof(w.scan) >= 2 * 2 * AIRS * AIRS, "room for them");
    lay_over(o, map, R, walls, los, states[m], ways + (ulong)m * GP, x, lane);
    Last l{o, w.val};
    l.bodies[0] = bodies + (s.b & 0xFFFFFF);
    l.bodies[1] = bodies + (s.c & 0xFFFFFF);
    l.turns[0] = turns + ((s.b >> 24) & 0xFFFFFF);
    l.turns[1] = turns + ((s.c >> 24) & 0xFFFFFF);
    l.nt[0] = (uint)(s.a >> 48);
    l.nt[1] = (uint)(s.b >> 48);
    bool odd = false;
    for (uint c = lane; c < o.nb[0] * o.nb[1]; c += 32) {
        uint2 e = o.ends[c];
        int us = lies(o, map, e.x, e.y, 0, odd), them = lies(o, map, e.y, e.x, 1, odd);
        w.val[c] = uchar4(int4(us, imax_(us - o.hurt[(e.y & E_POWER) != 0 ? 1 : 0], 0), them, imax_(them - o.hurt[(e.x & E_POWER) != 0 ? 1 : 0], 0)));
    }
    uint on[2][K];
    int k[2] = {1, 1};
    for (int z = 0; z < 2; z++) {
        on[z][0] = q.at[z];
        if (lane == 0) in_play<K>(l, w.play, z, 0, q.at[z]);
    }
    all_see();
    // (in floats until they find no better turn, then in pairs, in the same room)
    float rv;
    float odds[2][K];
    int basis[K];
    bool known = grow<K, float>(l, reinterpret_cast<threadgroup Room<K, float>&>(w.exact), reinterpret_cast<threadgroup Scan<K, float>&>(w.scan), w.play, on, k, rv, 1e-2f, odds, basis, false, lane) == 0;
    dd v;
    int why = grow<K, dd>(l, w.exact, w.scan, w.play, on, k, v, 1e-7f, odds, basis, known, lane);
    if (why == 2 && K < MK) return false;
    if (why != 0) {
        if (lane == 0) r.val = (short)why;
        return true;
    }
    uint2 rests = uint2(r.o[0] == 0 ? TILES_ALL : TILES_ASK);
    if (r.o[0] == 0) {
        // (what the other gets, as a lead, and a bit)
        for (uint z = 0; z < 2; z++) {
            uint t = tiles_mixed<K>(l, w.play, z, odds[z], k[z], (z == 0 ? -v.h : v.h) - 1e-3f, lane);
            rests[z] = tiles_turned(t, (int)(r.o[1] >> 60) & 7, false);
        }
    }
    if (lane != 0) return true;
    v = dd_add(v, dd_of(-r.here));
    int lo = q.lo - r.here, hi = r.here - q.hi;
    r.side[0] = dd_bits(v);
    r.side[1] = (ulong)(uint)lo << 32 | (ulong)(uint)hi;
    r.what = M_DONE;
    if (r.o[0] == 0) {
        r.o[1] = (r.o[1] & 0xF000000000000000UL) | (ulong)rests.x | (ulong)rests.y << 25;
    }
    last_put(last_table, lim[0], r.k[0], r.k[1], dd_bits(v), lo, hi, rests);
    if (r.o[0] != 0) last_put(last_table, lim[0], r.o[0], r.o[1], dd_bits(dd_neg(v)), hi, lo, rests);
    return true;
}

// Few games have more than a handful of turns in play, and the less room a group takes, the more
// of them a core works on at once: so all are begun in little room, and those that turn out to
// need more are begun again in much.
constant int FK = 12;
#define MIX_ARGS \
    constant GRules* worlds [[buffer(0)]], device const uchar* walls [[buffer(1)]], device const uchar* los [[buffer(3)]], \
    device const GState* states [[buffer(4)]], device const GWay* ways [[buffer(6)]], device const GBody* bodies [[buffer(8)]], \
    device const GTurn* turns [[buffer(9)]], device const uint2* ends [[buffer(10)]], device const GStand* stands [[buffer(11)]], \
    device const GNode* nodes [[buffer(16)]], device const ulong* keys [[buffer(17)]], device const GLine* lines [[buffer(18)]], \
    device const uint* cell_line [[buffer(19)]], device const uint* lim [[buffer(15)]], device const uint* game_miss [[buffer(22)]], \
    device ulong4* last_table [[buffer(25)]], device Trip& n [[buffer(26)]], device GMiss* misses [[buffer(27)]], \
    device const GMixed* mixed [[buffer(12)]], device uint* wide [[buffer(14)]], \
    uint gid [[threadgroup_position_in_grid]], uint lane [[thread_index_in_threadgroup]]
#define MIX_GIVES worlds, walls, los, states, ways, bodies, turns, ends, stands, nodes, keys, lines, cell_line, lim, game_miss, last_table, misses

kernel void ones_mixed(MIX_ARGS) {
    threadgroup MixRoom<FK> room;
    if (!mixed_one<FK>(room, mixed[gid], lane, MIX_GIVES) && lane == 0) wide[atomic_fetch_add_explicit(&n.n_wide, 1, memory_order_relaxed)] = gid;
}

kernel void wide_groups(device Trip& n [[buffer(26)]], uint gid [[thread_position_in_grid]]) {
    n.g_wide[0] = atomic_load_explicit(&n.n_wide, memory_order_relaxed);
    n.g_wide[1] = 1;
    n.g_wide[2] = 1;
}

kernel void ones_mixed_wide(MIX_ARGS) {
    threadgroup MixRoom<MK> room;
    mixed_one<MK>(room, mixed[wide[gid]], lane, MIX_GIVES);
}
