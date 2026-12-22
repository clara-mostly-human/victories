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

constant int MK = 10, MORE = 24;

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

// The game `m` of a rows and b columns: what it is worth and both sides' odds. False: no answer
// that holds (to 1e-7, in pairs).
template <int K, typename N>
[[clang::noinline]] bool small_game(thread const N* m, int a, int b, thread N& v, thread N* x, thread N* y) {
    if (a == 1 || b == 1) {
        int at = 0, n = a * b;
        for (int i = 1; i < n; i++) {
            if (a == 1 ? less(m[i], m[at]) : less(m[at], m[i])) at = i;
        }
        // (one side has one turn in play, so the entries are the other's)
        for (int i = 0; i < a; i++) x[i] = num<N>(a == 1 || i == at ? 1 : 0);
        for (int j = 0; j < b; j++) y[j] = num<N>(b == 1 || j == at ? 1 : 0);
        v = m[at];
        return true;
    }
    const int W = 2 * K + 1;
    N t[(K + 1) * (2 * K + 1)];
    int basis[K];
    N mn = m[0];
    for (int i = 1; i < a * b; i++) {
        if (less(m[i], mn)) mn = m[i];
    }
    N shift = add(num<N>(1), neg(mn));
    int w = a + b + 1;
    for (int i = 0; i < a; i++) {
        for (int j = 0; j < b; j++) t[i * W + j] = add(m[i * b + j], shift);
        for (int j = 0; j < a; j++) t[i * W + b + j] = num<N>(i == j ? 1 : 0);
        t[i * W + w - 1] = num<N>(1);
        basis[i] = b + i;
    }
    for (int j = 0; j < w; j++) t[a * W + j] = num<N>(j < b ? -1 : 0);
    int go = 0;
    for (; go < 200; go++) {
        // (the steepest column first; the first one once that has gone on for long)
        int en = -1;
        float best = -Near0<N>::zero;
        for (int j = 0; j < w - 1; j++) {
            if (hi(t[a * W + j]) < best) {
                en = j;
                if (go > 60) break;
                best = hi(t[a * W + j]);
            }
        }
        if (en < 0) break;
        int lv = -1;
        N ratio = num<N>(0);
        for (int i = 0; i < a; i++) {
            if (hi(t[i * W + en]) <= Near0<N>::zero) continue;
            N rhs = t[i * W + w - 1];
            if (hi(rhs) < 0) rhs = num<N>(0);
            N q = div(rhs, t[i * W + en]);
            float d = lv < 0 ? -1 : hi(add(q, neg(ratio)));
            if (d < -Near0<N>::tie || (d <= Near0<N>::tie && basis[i] < basis[lv])) {
                ratio = q;
                lv = i;
            }
        }
        if (lv < 0) return false;
        N p = t[lv * W + en];
        for (int j = 0; j < w; j++) t[lv * W + j] = div(t[lv * W + j], p);
        for (int i = 0; i <= a; i++) {
            N f = t[i * W + en];
            if (i == lv || (hi(f) == 0)) continue;
            f = neg(f);
            for (int j = 0; j < w; j++) t[i * W + j] = add(t[i * W + j], mul(f, t[lv * W + j]));
            t[i * W + en] = num<N>(0);
        }
        basis[lv] = en;
    }
    if (go == 200) return false;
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
    N sx = num<N>(0), sy = num<N>(0);
    for (int i = 0; i < a; i++) sx = add(sx, x[i]);
    for (int j = 0; j < b; j++) sy = add(sy, y[j]);
    if (fabs(hi(add(sx, num<N>(-1)))) > Near0<N>::odds || fabs(hi(add(sy, num<N>(-1)))) > Near0<N>::odds) return false;
    N back = neg(v);
    for (int j = 0; j < b; j++) {
        N s = back;
        for (int i = 0; i < a; i++) s = add(s, mul(x[i], m[i * b + j]));
        if (hi(s) < -Near0<N>::out) return false;
    }
    for (int i = 0; i < a; i++) {
        N s = back;
        for (int j = 0; j < b; j++) s = add(s, mul(y[j], m[i * b + j]));
        if (hi(s) > Near0<N>::out) return false;
    }
    return true;
}

kernel void mixed_groups(device Trip& n [[buffer(26)]], uint gid [[thread_position_in_grid]]) {
    groups(n.g_mixed, atomic_load_explicit(&n.n_mixed, memory_order_relaxed));
}

// Our lead after our turn `i` and theirs `j`.
inline int tick_gain(device const GGame& q, device const GTurn* turns, device const GEnd* ends, device const uint2* hits, thread const int* hurt, uint i, uint j) {
    uint a = turns[q.turns[0] + i].body, b = turns[q.turns[1] + j].body;
    device const GEnd& end = ends[q.ends + a * q.nb[1] + b];
    int us = end.hp[0], them = end.hp[1];
    if ((hits[q.first[0] + i][b >> 5] >> (b & 31)) & 1) them = imax_(them - hurt[end.powered & 1], 0);
    if ((hits[q.first[1] + j][a >> 5] >> (a & 31)) & 1) us = imax_(us - hurt[(end.powered >> 1) & 1], 0);
    return imax_(us, 0) - imax_(them, 0);
}

// (`worst`: what each turn holds against every answer, from `last_bounds`; the smallest number
// for a turn that is none. `K`: turns in play, a side, there is room for.)
template <int K>
inline void mix(constant GRules* worlds, device const GGame* games, device const GTurn* turns, device const GEnd* ends, device const uint2* hits, device const GBounds* bounds, device const int* worst, device const uint* lim, device uint* game_miss, device ulong4* last_table, device Trip& n, device GMiss* misses, uint gid) {
    uint g = game_miss[(K == MK ? 1 : 2) * n.cap_miss + gid];
    device const GGame& q = games[g];
    device GMiss& r = misses[game_miss[g]];
    constant GRules& R = worlds[q.world_x & 127];
    int hurt[2] = {0, 0};
    if (R.gun >= 0) {
        hurt[0] = shot_damage(R, R.gun, false);
        hurt[1] = shot_damage(R, R.gun, true);
    }
    uint nt[2] = {q.first[1] - q.first[0], q.nt1};
    uint on[2][K];
    int k[2] = {1, 1};
    for (int z = 0; z < 2; z++) {
        int best = (int)0x80000000;
        on[z][0] = 0;
        for (uint i = 0; i < nt[z]; i++) {
            int w = worst[q.first[z] + i];
            if (w > best) {
                best = w;
                on[z][0] = i;
            }
        }
    }
    // (in floats until they find no better turn, then in pairs)
    {
    float m[K * K], x[K], y[K], v;
    bool rough = true;
    for (int go = 0; go < 2 * K + 20 && rough; go++) {
        for (int i = 0; i < k[0]; i++) {
            for (int j = 0; j < k[1]; j++) m[i * k[1] + j] = tick_gain(q, turns, ends, hits, hurt, on[0][i], on[1][j]);
        }
        if (!small_game<K>(m, k[0], k[1], v, x, y)) break;
        int had[2] = {k[0], k[1]};
        rough = false;
        for (int z = 0; z < 2; z++) {
            float best = (z == 0 ? v : -v) + 1e-2f;
            uint put = 0xFFFFFFFF;
            int mix[K], c = 0;
            for (int j = 0; j < had[1 - z]; j++) {
                if ((z == 0 ? y[j] : x[j]) > 1e-6f) mix[c++] = j;
            }
            for (uint i = 0; i < nt[z]; i++) {
                if (worst[q.first[z] + i] == (int)0x80000000) continue;
                float s = 0;
                for (int e = 0; e < c; e++) {
                    int j = mix[e];
                    s += z == 0 ? y[j] * tick_gain(q, turns, ends, hits, hurt, i, on[1][j]) : -x[j] * tick_gain(q, turns, ends, hits, hurt, on[0][j], i);
                }
                if (s > best) {
                    bool in = false;
                    for (int j = 0; j < had[z]; j++) in |= on[z][j] == i;
                    if (in) continue;
                    best = s;
                    put = i;
                }
            }
            if (put != 0xFFFFFFFF && k[z] < K) {
                rough = true;
                on[z][k[z]++] = put;
            }
        }
    }
    }
    dd m[K * K], x[K], y[K], v;
    for (int go = 0; go < 2 * K + 20; go++) {
        for (int i = 0; i < k[0]; i++) {
            for (int j = 0; j < k[1]; j++) m[i * k[1] + j] = dd_of(tick_gain(q, turns, ends, hits, hurt, on[0][i], on[1][j]));
        }
        if (!small_game<K>(m, k[0], k[1], v, x, y)) {
            r.val = 1;
            return;
        }
        bool more = false, full = false;
        int had[2] = {k[0], k[1]};
        for (int z = 0; z < 2; z++) {
            // (ours: the most over their mix; theirs: the least over ours)
            dd best = z == 0 ? v : dd_neg(v);
            uint put = 0xFFFFFFFF;
            for (uint i = 0; i < nt[z]; i++) {
                if (worst[q.first[z] + i] == (int)0x80000000) continue;
                dd s = dd_of(0);
                for (int j = 0; j < had[1 - z]; j++) {
                    dd p = z == 0 ? y[j] : x[j];
                    if (p.h <= 1e-12f) continue;
                    int c = z == 0 ? tick_gain(q, turns, ends, hits, hurt, i, on[1][j]) : -tick_gain(q, turns, ends, hits, hurt, on[0][j], i);
                    s = dd_add(s, dd_mul(p, dd_of(c)));
                }
                if (dd_add(s, dd_neg(best)).h > 1e-7f) {
                    bool in = false;
                    for (int j = 0; j < had[z]; j++) in |= on[z][j] == i;
                    if (in) continue;
                    best = s;
                    put = i;
                }
            }
            if (put != 0xFFFFFFFF) {
                more = true;
                if (k[z] == K) {
                    full = true;
                } else {
                    on[z][k[z]++] = put;
                }
            }
        }
        if (full) {
            r.val = 2;
            if (K == MK) game_miss[2 * n.cap_miss + atomic_fetch_add_explicit(&n.n_more, 1, memory_order_relaxed)] = g;
            return;
        }
        if (!more) {
            v = dd_add(v, dd_of(-r.here));
            int lo = atomic_load_explicit(&bounds[g].floor, memory_order_relaxed) - r.here, hi = r.here - atomic_load_explicit(&bounds[g].ceiling, memory_order_relaxed);
            r.side[0] = dd_bits(v);
            r.side[1] = (ulong)(uint)lo << 32 | (ulong)(uint)hi;
            r.what = M_DONE;
            r.val = 0;
            table_put(last_table, lim[0], r.k[0], r.k[1], dd_bits(v), lo, hi);
            table_put(last_table, lim[0], r.o[0], r.o[1], dd_bits(dd_neg(v)), hi, lo);
            return;
        }
    }
    r.val = 3;
}


kernel void ones_mixed(constant GRules* worlds [[buffer(0)]],
                       device const GGame* games [[buffer(7)]],
                       device const GTurn* turns [[buffer(9)]],
                       device const GEnd* ends [[buffer(11)]],
                       device const uint2* hits [[buffer(12)]],
                       device const GBounds* bounds [[buffer(14)]],
                       device const int* worst [[buffer(15)]],
                       device const uint* lim [[buffer(17)]],
                       device uint* game_miss [[buffer(22)]],
                       device ulong4* last_table [[buffer(25)]],
                       device Trip& n [[buffer(26)]],
                       device GMiss* misses [[buffer(27)]],
                       uint gid [[thread_position_in_grid]]) {
    if (gid < atomic_load_explicit(&n.n_mixed, memory_order_relaxed)) mix<MK>(worlds, games, turns, ends, hits, bounds, worst, lim, game_miss, last_table, n, misses, gid);
}
// The few that need more turns.
kernel void ones_mixed_more(constant GRules* worlds [[buffer(0)]],
                            device const GGame* games [[buffer(7)]],
                            device const GTurn* turns [[buffer(9)]],
                            device const GEnd* ends [[buffer(11)]],
                            device const uint2* hits [[buffer(12)]],
                            device const GBounds* bounds [[buffer(14)]],
                            device const int* worst [[buffer(15)]],
                            device const uint* lim [[buffer(17)]],
                            device uint* game_miss [[buffer(22)]],
                            device ulong4* last_table [[buffer(25)]],
                            device Trip& n [[buffer(26)]],
                            device GMiss* misses [[buffer(27)]],
                            uint gid [[thread_position_in_grid]]) {
    if (gid < atomic_load_explicit(&n.n_more, memory_order_relaxed)) mix<MORE>(worlds, games, turns, ends, hits, bounds, worst, lim, game_miss, last_table, n, misses, gid);
}

kernel void more_groups(device Trip& n [[buffer(26)]], uint gid [[thread_position_in_grid]]) {
    groups(n.g_more, atomic_load_explicit(&n.n_more, memory_order_relaxed));
}
