// One tick back over every position of the movement map, both moving at once (WAITS, PLACES, GOS, HOMES come from lib.rs).
//
// A worth goes from -32767 to 32767 (250 to 1 hp), ours above 0. A table is by our wait, their wait, our home, then their place: what is
// read for the homes of one pair of waits lies together.

#include <metal_stdlib>
using namespace metal;

// A worth is a short, or with FINE a float in the same units; WIDE is what sums of it are made in. A tick later leaves
// FADE of it.
#ifdef FINE
typedef float WORTH;
typedef float WIDE;
#else
typedef short WORTH;
typedef int WIDE;
#endif
static inline WORTH later(float x) {
#ifdef FINE
    return x * FADE;
#else
    return (short)rint(x * FADE);
#endif
}

constant uint NONE = 0xFFFFFFFF;
constant uint WALL = 0xFFFF;
// What the waits of this run allow each side (ours, theirs): 0 stands still, 1 may step, 2 may dash, 3 both.
constant uint CA [[function_constant(0)]];
constant uint CB [[function_constant(1)]];
constant uint NA = 1 + 8 * (CA & 1) + 8 * (CA >> 1);
constant uint NB = 1 + 8 * (CB & 1) + 8 * (CB >> 1);
constant uint BGOES = 1 | (CB & 1 ? 0x1FEu : 0u) | (CB >> 1 ? 0x1FE00u : 0u);
constant bool OFF [[function_constant(2)]];
static inline uint go_a(uint i) { return CA == 2 && i > 0 ? i + 8 : i; }
static inline uint go_b(uint i) { return CB == 2 && i > 0 ? i + 8 : i; }
static inline uint kind(uint go) { return go == 0 ? 0 : go < 9 ? 1 : 2; }


// One run: which kind of waits it has and where its part of the list of open positions begins; where its pairs of waits,
// homes and places are in `lists`, how many homes; and what this tick's weapons and power-ups ask the setups with, for ours
// (x, y) and for theirs.
struct Which {
    uint kind, from, waits, homes, n_homes, places, pad[2];
    uint4 arms;
};

struct Row {
    uint b, h, w, at, pair;
    uint wa[3], wb[3];
};
static inline Row row_at(uint w, uint h, uint b, constant uchar* next, device const uint* pairs) {
    Row r;
    r.b = b;
    r.h = h;
    r.w = w;
    const uint wa = w / WAITS, wb = w % WAITS;
    r.at = (w * HOMES + h) * PLACES + b;
    r.pair = pairs[h * PLACES + b];
    for (uint k = 0; k < 3; k++) {
        r.wa[k] = next[wa * 3 + k] * WAITS * HOMES * PLACES;
        r.wb[k] = next[wb * 3 + k] * HOMES * PLACES;
    }
    return r;
}

// ---- what can be had right there

// The setups by where the two stand (our home, their place): ours from x to y in `needs` and `nets`, theirs from z to w,
// the largest first. What a setup needs and what a position has are 14 fields of 4 bits (`setuppack`): a setup is on where
// no field of the position is larger than its own.
static inline uint over(uint has, uint needs) {
    constexpr uint HALF = 0x0f0f0f0f, OVER = 0x10101010;
    return (((needs & HALF) | OVER) - (has & HALF)) & (((needs >> 4 & HALF) | OVER) - (has >> 4 & HALF)) & OVER;
}

// Those the weapons and power-ups of this tick allow, each with what it needs of the feet (6 fields) and its worth; theirs
// have a part of their own.
kernel void hot(device const uint4* starts [[buffer(14)]], device const uint2* needs [[buffer(15)]], device const short* nets [[buffer(16)]],
                device uint2* hots [[buffer(17)]], device ushort2* many [[buffer(18)]], constant Which& which [[buffer(30)]],
                uint id [[thread_position_in_grid]]) {
    const uint4 s = starts[id];
    ushort2 n = 0;
    for (uint z = 0; z < 2; z++) {
        const uint2 has = z == 0 ? which.arms.xy : which.arms.zw;
        const uint from = z == 0 ? s.x : s.z, to = z == 0 ? s.y : s.w, first = from + z * SETUPS;
        for (uint k = from; k < to; k++) {
            const uint2 x = needs[k];
            if ((over(has.x, x.x) & over(has.y, x.y)) != 0x10101010) continue;
            const uint feet = (x.x & 0xFFF) | (x.x >> 24 | (x.y & 0xF) << 8) << 12;
            hots[first + n[z]++] = uint2(feet, nets[k]);
        }
    }
    many[id] = n;
}

static inline short best(uint from, uint n, uint has, device const uint2* hots) {
    for (uint k = from; k < from + n; k++) {
        const uint2 x = hots[k];
        if (over(has, x.x) == 0x10101010) return x.y;
    }
    return 0;
}
// x: ours, y: theirs (0: none)
static inline short2 marks_of(Row r, device const uint4* starts, device const uint2* hots, device const ushort2* many, constant uint2* feet) {
    const uint at = r.h * PLACES + r.b;
    const ushort2 n = many[at];
    if (all(n == 0)) return 0;
    const uint4 s = starts[at];
    const uint2 has = feet[r.w];
    return short2(best(s.x, n.x, has.x, hots), best(s.z + SETUPS, n.y, has.y, hots));
}
// Whoever has a setup on can take it or play on; with both on it lies between the two.
static inline WORTH marked(WORTH x, short2 mark) {
    const WORTH ours = mark.x, theirs = -mark.y;
    if (mark.x > 0 && mark.y > 0) return clamp(x, theirs, ours);
    return mark.x > 0 ? max(x, ours) : mark.y > 0 ? min(x, theirs) : x;
}

// Where a pair of moves leads: in `then`, without the part of the waits.
static inline uint ends_at(uint ga, uint gb, uint h, uint b, uint pair, constant uint* ours, device const ushort* theirs, device const uint2* rows,
                           device const uint* hits) {
    const uint to = ours[h * GOS + ga];
    if (pair != 0) {
        const uint2 way = rows[(pair - 1) * GOS + ga];
        if (way.x >> gb & 1) {
            const uint hit = hits[way.y + popcount(way.x & ((1u << gb) - 1))];
            return (hit >> 16) * PLACES + (hit & 0xFFFF);
        }
    }
    return (to & 0xFFFF) * PLACES + theirs[((to >> 16) * PLACES + b) * GOS + gb];
}

// The far end: nothing but what can be had right there.
kernel void ends(device WORTH* now [[buffer(1)]], constant uchar* next [[buffer(4)]], device const uint* pairs [[buffer(5)]],
                 constant uint* lists [[buffer(9)]], device const uint4* starts [[buffer(14)]], device const uint2* hots [[buffer(17)]],
                 device const ushort2* many [[buffer(18)]], constant uint2* feet [[buffer(19)]], constant Which& which [[buffer(30)]],
                 uint2 id [[thread_position_in_grid]]) {
    const Row r = row_at(lists[which.waits + id.y / which.n_homes], lists[which.homes + id.y % which.n_homes], lists[which.places + id.x], next, pairs);
    now[r.at] = r.pair == NONE ? 0 : marked(0, marks_of(r, starts, hots, many, feet));
}

// The worth of a position where a side can choose for certain without losing by it; the others are put on the list with
// the middle of their floor and ceiling.
kernel void back(device const WORTH* then [[buffer(0)]], device WORTH* now [[buffer(1)]], constant uint* ours [[buffer(2)]],
                 device const ushort* theirs [[buffer(3)]], constant uchar* next [[buffer(4)]], device const uint* pairs [[buffer(5)]],
                 device const uint2* rows [[buffer(6)]], device const uint* hits [[buffer(7)]], constant uint* lists [[buffer(9)]],
                 device uint* open [[buffer(10)]], device atomic_uint* opens [[buffer(11)]], device const uint4* starts [[buffer(14)]],
                 device const uint2* hots [[buffer(17)]], device const ushort2* many [[buffer(18)]], constant uint2* feet [[buffer(19)]],
                 constant Which& which [[buffer(30)]], uint2 id [[thread_position_in_grid]]) {
    const Row r = row_at(lists[which.waits + id.y / which.n_homes], lists[which.homes + id.y % which.n_homes], lists[which.places + id.x], next, pairs);
    bool mixes = false;
    if (r.pair == NONE) {
        now[r.at] = 0;
    } else {
        uint b2s[GOS];
        WORTH most[GOS];
#pragma unroll
        for (uint j = 0; j < NB; j++) {
            b2s[j] = theirs[r.b * GOS + go_b(j)];
            most[j] = -32767;
        }
        // (a go that is blocked reads the value of standing still, and is left out)
        WORTH lo = -32767;
        for (uint i = 0; i < NA; i++) {
            const uint ga = go_a(i), to = ours[r.h * GOS + ga];
            if (to == NONE) continue;
            const uint home = (to & 0xFFFF) * PLACES, mirror = to >> 16, wa = r.wa[kind(ga)];
            const uint2 way = r.pair == 0 ? uint2(0) : rows[(r.pair - 1) * GOS + ga];
            WORTH least = 32767;
            if (mirror == 0 && !simd_any((way.x & BGOES) != 0)) {
#pragma unroll
                for (uint j = 0; j < NB; j++) {
                    const bool can = b2s[j] != WALL;
                    const WORTH v = then[wa + r.wb[kind(go_b(j))] + home + (can ? b2s[j] : b2s[0])];
                    least = can ? min(least, v) : least;
                    most[j] = max(most[j], v);
                }
            } else {
#pragma unroll
                for (uint j = 0; j < NB; j++) {
                    const uint gb = go_b(j);
                    if (b2s[j] == WALL) continue;
                    const WORTH v = then[wa + r.wb[kind(gb)] + ends_at(ga, gb, r.h, r.b, r.pair, ours, theirs, rows, hits)];
                    least = min(least, v);
                    most[j] = max(most[j], v);
                }
            }
            lo = max(lo, least);
        }
        WORTH hi = 32767;
#pragma unroll
        for (uint j = 0; j < NB; j++) {
            if (b2s[j] != WALL) hi = min(hi, most[j]);
        }
        const short2 mark = marks_of(r, starts, hots, many, feet);
        lo = marked(later(lo), mark);
        hi = marked(later(hi), mark);
        mixes = lo < hi;
        now[r.at] = (WORTH)((WIDE(lo) + WIDE(hi)) / 2);
    }
    if (CA != 0 && CB != 0) {
        const uint n = simd_sum(uint(mixes)), mine = simd_prefix_exclusive_sum(uint(mixes));
        if (n > 0) {
            uint at = 0;
            if (simd_is_first()) at = atomic_fetch_add_explicit(&opens[which.kind], n, memory_order_relaxed);
            at = simd_broadcast_first(at);
            if (mixes) open[which.from + at + mine] = r.at;
        }
    }
}

// How many groups each list needs; the counts begin anew.
struct Groups {
    uint x, y, z, n;
};
kernel void mix_groups(device uint* opens [[buffer(11)]], device Groups* groups [[buffer(12)]], uint id [[thread_position_in_grid]]) {
    groups[id] = Groups{(opens[id] + 31) / 32, 1, 1, opens[id]};
    opens[id] = 0;
}

// Both sides mix: the simplex on the small table of the game, then what both mixes are sure of against every answer (after
// `by_lane` in crates/gpu/games, branch claude/many-games).
template <uint NA_MOST, uint NB_MOST>
static inline float2 play(thread WORTH* a, uint m, uint n, WIDE low, WIDE top) {
    // First what nobody needs is left out: goes that give no more anywhere than the surest one is sure of. The surest one
    // itself has to stay, also if it gives the same everywhere: a mix of the others can be worth less.
    for (uint again = 0; again < 2; again++) {
        uint surest = 0, lowest = 0;
        WORTH sure = -32767, most[NA_MOST], ceiling = 32767, least[NB_MOST], top_of[NB_MOST];
        for (uint j = 0; j < n; j++) {
            least[j] = 32767;
            top_of[j] = -32767;
        }
        for (uint i = 0; i < m; i++) {
            WORTH lo = 32767, hi = -32767;
            for (uint j = 0; j < n; j++) {
                const WORTH v = a[i * NB_MOST + j];
                lo = min(lo, v);
                hi = max(hi, v);
                least[j] = min(least[j], v);
                top_of[j] = max(top_of[j], v);
            }
            most[i] = hi;
            if (lo > sure) {
                sure = lo;
                surest = i;
            }
        }
        for (uint j = 0; j < n; j++) {
            if (top_of[j] < ceiling) {
                ceiling = top_of[j];
                lowest = j;
            }
        }
        uchar cols[NB_MOST];
        uint n2 = 0, m2 = 0;
        for (uint j = 0; j < n; j++) {
            if (least[j] < ceiling || j == lowest) cols[n2++] = j;
        }
        for (uint i = 0; i < m; i++) {
            if (most[i] <= sure && i != surest) continue;
            for (uint j = 0; j < n2; j++) a[m2 * NB_MOST + j] = a[i * NB_MOST + cols[j]];
            m2++;
        }
        const bool same = m2 == m && n2 == n;
        m = m2;
        n = n2;
        if (same) break;
    }
    constexpr float NUDGE = 1e-5f;
    const uint w = NB_MOST + 1;
    float t[(NA_MOST + 1) * (NB_MOST + 1)];
    uchar row[NA_MOST], col[NB_MOST];   // who is in the mix: 0.. columns, 128.. rows
    const float scale = 1.0f / float(top - low);
    for (uint i = 0; i < m; i++) {
        for (uint j = 0; j < n; j++) t[i * w + j] = fma(float(a[i * NB_MOST + j] - low), scale, 1.0f);
        t[i * w + n] = 1.0f + NUDGE * fract(i * 0.6180340f + 0.1f);
        row[i] = 128 + i;
    }
    for (uint j = 0; j < n; j++) {
        t[m * w + j] = -1.0f;
        col[j] = j;
    }
    t[m * w + n] = 0;
    for (uint step = 0; step < 40; step++) {
        int q = -1, p = -1;
        float best = -1e-6f, ratio = INFINITY;
        for (uint j = 0; j < n; j++) {
            const float v = t[m * w + j];
            if (v < best) {
                best = v;
                q = j;
            }
        }
        if (q < 0) break;
        for (uint i = 0; i < m; i++) {
            const float v = t[i * w + q];
            if (v > 1e-5f) {
                const float x = max(t[i * w + n], 0.0f) / v;
                if (x < ratio) {
                    ratio = x;
                    p = i;
                }
            }
        }
        if (p < 0) break;
        const float inv = 1.0f / t[p * w + q];
        for (uint j = 0; j <= n; j++) t[p * w + j] *= inv;
        for (uint i = 0; i <= m; i++) {
            if (int(i) == p) continue;
            const float f = t[i * w + q];
            t[i * w + q] = 0;
            for (uint j = 0; j <= n; j++) t[i * w + j] = fma(-f, t[p * w + j], t[i * w + j]);
            t[i * w + q] = -f * inv;
        }
        t[p * w + q] = inv;
        const uchar s = row[p];
        row[p] = col[q];
        col[q] = s;
    }
    float x[NA_MOST], y[NB_MOST], sx = 0, sy = 0;
    for (uint i = 0; i < m; i++) x[i] = 0;
    for (uint j = 0; j < n; j++) y[j] = 0;
    for (uint i = 0; i < m; i++) {
        if (row[i] < 128) {
            const float v = max(t[i * w + n], 0.0f);
            y[row[i]] = v;
            sy += v;
        }
    }
    for (uint j = 0; j < n; j++) {
        if (col[j] >= 128) {
            const float v = max(t[m * w + j], 0.0f);
            x[col[j] - 128] = v;
            sx += v;
        }
    }
    float lo = INFINITY, hi = -INFINITY, up[NB_MOST];
    for (uint j = 0; j < n; j++) up[j] = 0;
    for (uint i = 0; i < m; i++) {
        float s = 0;
        for (uint j = 0; j < n; j++) {
            const float v = float(a[i * NB_MOST + j] - low);
            s = fma(y[j], v, s);
            up[j] = fma(x[i], v, up[j]);
        }
        hi = max(hi, s);
    }
    for (uint j = 0; j < n; j++) lo = min(lo, up[j]);
    lo = lo / sx + low;
    hi = hi / sy + low;
    return float2(lo, hi);
}

template <uint NA_MOST, uint NB_MOST>
[[kernel]] void mix(device const WORTH* then [[buffer(0)]], device WORTH* now [[buffer(1)]], constant uint* ours [[buffer(2)]],
                device const ushort* theirs [[buffer(3)]], constant uchar* next [[buffer(4)]], device const uint* pairs [[buffer(5)]],
                device const uint2* rows [[buffer(6)]], device const uint* hits [[buffer(7)]], device const uint* open [[buffer(10)]], device const Groups* groups [[buffer(12)]],
                device float* off [[buffer(13)]], device const uint4* starts [[buffer(14)]], device const uint2* hots [[buffer(17)]],
                device const ushort2* many [[buffer(18)]], constant uint2* feet [[buffer(19)]], constant Which& which [[buffer(30)]], uint id [[thread_position_in_grid]]) {
    if (id >= groups[which.kind].n) return;
    const uint is = open[which.from + id];
    const Row r = row_at(is / (HOMES * PLACES), is / PLACES % HOMES, is % PLACES, next, pairs);
    WORTH a[NA_MOST * NB_MOST];
    uint m = 0, n = 0;
    uchar gbs[NB_MOST];
    for (uint j = 0; j < NB; j++) {
        if (theirs[r.b * GOS + go_b(j)] != WALL) gbs[n++] = go_b(j);
    }
    WIDE low = 32767, top = -32767;
    for (uint i = 0; i < NA; i++) {
        const uint ga = go_a(i);
        if (ours[r.h * GOS + ga] == NONE) continue;
        for (uint j = 0; j < n; j++) {
            const WORTH v = then[r.wa[kind(ga)] + r.wb[kind(gbs[j])] + ends_at(ga, gbs[j], r.h, r.b, r.pair, ours, theirs, rows, hits)];
            a[m * NB_MOST + j] = v;
            low = min(low, WIDE(v));
            top = max(top, WIDE(v));
        }
        m++;
    }
    const float2 sure = play<NA_MOST, NB_MOST>(a, m, n, low, top);
    const float lo = sure.x, hi = sure.y;
    now[r.at] = marked(later((lo + hi) * 0.5f), marks_of(r, starts, hots, many, feet));
    if (OFF) off[which.from + id] = hi - lo;
}

// (the size of an array has to be known before the constants are)
#define MIX(name, m, n) template [[host_name(name)]] [[kernel]] decltype(mix<m, n>) mix<m, n>
MIX("mix_9_9", 9, 9);
MIX("mix_9_17", 9, 17);
MIX("mix_17_9", 17, 9);
MIX("mix_17_17", 17, 17);
