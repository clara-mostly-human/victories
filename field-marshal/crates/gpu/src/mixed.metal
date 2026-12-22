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

// The game `m` of a rows and b columns: what it is worth and both sides' odds. False: no answer
// that holds to 1e-7.
template <int K>
[[clang::noinline]] bool small_game(thread const dd* m, int a, int b, thread dd& v, thread dd* x, thread dd* y) {
    if (a == 1 || b == 1) {
        int at = 0, n = a * b;
        for (int i = 1; i < n; i++) {
            if (a == 1 ? dd_lt(m[i], m[at]) : dd_lt(m[at], m[i])) at = i;
        }
        // (one side has one turn in play, so the entries are the other's)
        for (int i = 0; i < a; i++) x[i] = dd_of(a == 1 || i == at ? 1 : 0);
        for (int j = 0; j < b; j++) y[j] = dd_of(b == 1 || j == at ? 1 : 0);
        v = m[at];
        return true;
    }
    const int W = 2 * K + 1;
    dd t[(K + 1) * (2 * K + 1)];
    int basis[K];
    dd mn = m[0];
    for (int i = 1; i < a * b; i++) {
        if (dd_lt(m[i], mn)) mn = m[i];
    }
    dd shift = dd_add(dd_of(1), dd_neg(mn));
    int w = a + b + 1;
    for (int i = 0; i < a; i++) {
        for (int j = 0; j < b; j++) t[i * W + j] = dd_add(m[i * b + j], shift);
        for (int j = 0; j < a; j++) t[i * W + b + j] = dd_of(i == j ? 1 : 0);
        t[i * W + w - 1] = dd_of(1);
        basis[i] = b + i;
    }
    for (int j = 0; j < w; j++) t[a * W + j] = dd_of(j < b ? -1 : 0);
    int go = 0;
    for (; go < 200; go++) {
        // (the steepest column first; the first one once that has gone on for long)
        int en = -1;
        float best = -1e-9f;
        for (int j = 0; j < w - 1; j++) {
            if (t[a * W + j].h < best) {
                en = j;
                if (go > 60) break;
                best = t[a * W + j].h;
            }
        }
        if (en < 0) break;
        int lv = -1;
        dd ratio = dd_of(0);
        for (int i = 0; i < a; i++) {
            if (t[i * W + en].h <= 1e-9f) continue;
            dd rhs = t[i * W + w - 1];
            if (rhs.h < 0) rhs = dd_of(0);
            dd q = dd_div(rhs, t[i * W + en]);
            float d = lv < 0 ? -1 : dd_add(q, dd_neg(ratio)).h;
            if (d < -1e-12f || (d <= 1e-12f && basis[i] < basis[lv])) {
                ratio = q;
                lv = i;
            }
        }
        if (lv < 0) return false;
        dd p = t[lv * W + en];
        for (int j = 0; j < w; j++) t[lv * W + j] = dd_div(t[lv * W + j], p);
        for (int i = 0; i <= a; i++) {
            dd f = t[i * W + en];
            if (i == lv || (f.h == 0 && f.l == 0)) continue;
            f = dd_neg(f);
            for (int j = 0; j < w; j++) t[i * W + j] = dd_add(t[i * W + j], dd_mul(f, t[lv * W + j]));
            t[i * W + en] = dd_of(0);
        }
        basis[lv] = en;
    }
    if (go == 200) return false;
    dd one = dd_div(dd_of(1), t[a * W + w - 1]);
    for (int j = 0; j < b; j++) y[j] = dd_of(0);
    for (int i = 0; i < a; i++) {
        if (basis[i] < b) y[basis[i]] = dd_mul(t[i * W + w - 1], one);
        x[i] = dd_mul(t[a * W + b + i], one);
        if (x[i].h < 0) x[i] = dd_of(0);
    }
    for (int j = 0; j < b; j++) {
        if (y[j].h < 0) y[j] = dd_of(0);
    }
    v = dd_add(one, dd_neg(shift));
    // our mix must hold the worth against every column, and theirs give no row more
    dd sx = dd_of(0), sy = dd_of(0);
    for (int i = 0; i < a; i++) sx = dd_add(sx, x[i]);
    for (int j = 0; j < b; j++) sy = dd_add(sy, y[j]);
    if (fabs(dd_add(sx, dd_of(-1)).h) > 1e-9f || fabs(dd_add(sy, dd_of(-1)).h) > 1e-9f) return false;
    dd back = dd_neg(v);
    for (int j = 0; j < b; j++) {
        dd s = back;
        for (int i = 0; i < a; i++) s = dd_add(s, dd_mul(x[i], m[i * b + j]));
        if (s.h < -1e-7f) return false;
    }
    for (int i = 0; i < a; i++) {
        dd s = back;
        for (int j = 0; j < b; j++) s = dd_add(s, dd_mul(y[j], m[i * b + j]));
        if (s.h > 1e-7f) return false;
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
inline void mix(constant GRules* worlds, device const GGame* games, device const GTurn* turns, device const GEnd* ends, device const uint2* hits, device const GBounds* bounds, device const int* worst, device const uint* lim, device const uint* game_miss, device ulong4* last_table, device Trip& n, device GMiss* misses, uint gid) {
    uint g = game_miss[n.cap_miss + gid];
    device const GGame& q = games[g];
    device GMiss& r = misses[game_miss[g]];
    if (K != MK && r.val != 2) return;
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
                       device const uint* game_miss [[buffer(22)]],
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
                            device const uint* game_miss [[buffer(22)]],
                            device ulong4* last_table [[buffer(25)]],
                            device Trip& n [[buffer(26)]],
                            device GMiss* misses [[buffer(27)]],
                            uint gid [[thread_position_in_grid]]) {
    if (gid < atomic_load_explicit(&n.n_mixed, memory_order_relaxed)) mix<MORE>(worlds, games, turns, ends, hits, bounds, worst, lim, game_miss, last_table, n, misses, gid);
}
