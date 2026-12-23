
// ================================================================ one board
//
// Most positions are worth nothing, and from one tick to the next few change. So there is one table for all ticks, in blocks:
// a block has the worths of a pair of places by both waits, and `idx` says which block a pair has (0: all zeros, below OWN: from the far
// part, never written). Going back a tick only those positions are looked at in which another setup is on than a tick
// later, or after which a position changed.

constant uint N_PAIRS = HOMES * PLACES;
constant uint BLOCK = WAITS * WAITS;
constant uint GOT = 0x10101010;
// (KIND_OF and CANS come from lib.rs: by what the waits allow, the kind of a pair of waits; the waits that allow just that.
// `rooms`: by kind, where its part of the lists begins, and after 16 of them how much it holds)

// tick: which one this is; own: the first block that may be written; blocks: how many there are; setups: how many (theirs come
// that much after ours in `hots`); arms, before: what this tick's weapons and power-ups ask with, and the tick's after it.
struct Look {
    uint kind, tick, own, blocks, setups, changed, pad[2];
    uint2 arms, before;
};

// What a pair's masks are: first a word for each pair (is there anything), then WAITS words for each (our wait) with a bit for each of theirs.
static inline uint masks(uint pair) { return N_PAIRS + pair * WAITS; }

static inline uint2 packed(uint4 x) { return uint2(x.y | (x.w & 0x3FF) << 22, x.z | (x.w >> 10) << 22); }
static inline short net_of(uint2 x) { return x.x >> 22 | (x.y >> 22) << 10; }

// The setups that are on by the weapons, and the positions in which another one is on than a tick later.
// sets: what a setup asks of weapons and power-ups, the waits of the seeker and of the other it fits, its worth.
kernel void turn_hot(device const uchar* when [[buffer(8)]], device const uint4* starts [[buffer(14)]], device const uint4* sets [[buffer(15)]],
                     device uint* turned [[buffer(18)]], device uint2* hots [[buffer(19)]], device ushort2* many [[buffer(20)]],
                     constant uint* rooms [[buffer(21)]], constant Look& look [[buffer(30)]], uint id [[thread_position_in_grid]]) {
    turned[id] = 0;
    if (when[id] > look.tick) return;
    const uint4 s = starts[id];
    ushort2 n = 0;
    uint out[WAITS];
    for (uint w = 0; w < WAITS; w++) out[w] = 0;
    for (uint z = 0; z < 2; z++) {
        const uint from = z == 0 ? s.x : s.z, to = z == 0 ? s.y : s.w, first = from + z * look.setups;
        if (from == to) continue;
        uint covered[WAITS];
        for (uint w = 0; w < WAITS; w++) covered[w] = 0;
        for (uint k = from; k < to; k++) {
            const uint4 x = sets[k];
            const bool is = over(look.arms[z], x.x) == GOT, was = over(look.before[z], x.x) == GOT;
            if (is) hots[first + n[z]++] = packed(x);
            if (!is && !was) continue;
            const uint rows = z == 0 ? x.y : x.z, cols = z == 0 ? x.z : x.y;
            const bool both = is && was;
            for (uint w = 0; w < WAITS; w++) {
                const uint here = rows >> w & 1 ? cols & ~covered[w] : 0;
                if (both) covered[w] |= here;
                else out[w] |= here;
            }
        }
    }
    many[id] = n;
    uint any = 0;
    for (uint w = 0; w < WAITS; w++) any |= out[w];
    if (any == 0) return;
    turned[id] = 1;
    for (uint w = 0; w < WAITS; w++) turned[masks(id) + w] = out[w];
}

// The waits after which a go of this kind leaves one of those in `row`.
static inline uint before(uint row, uint kind, constant uchar* next) {
    uint bits = 0;
    if (row == 0) return 0;
    for (uint x = 0; x < WAITS; x++) {
        const uint to = next[x * 3 + kind];
        bits |= to == 255 ? 0 : (row >> to & 1) << x;
    }
    return bits;
}

// First half: by where we are after our go and where they are before theirs, the waits (ours after, theirs before) from which one of
// their goes leads to a changed position.
kernel void turn_reply(device const ushort* theirs [[buffer(3)]], constant uchar* next [[buffer(4)]], device const uchar* when [[buffer(8)]],
                       device const uint* then [[buffer(16)]], device uint* reply [[buffer(22)]], constant Look& look [[buffer(30)]],
                       uint id [[thread_position_in_grid]]) {
    reply[id] = 0;
    const uint h = id / PLACES, b = id % PLACES;
    uint after[3 * WAITS], got = 0;
    for (uint gb = 0; gb < GOS; gb++) {
        const uint b2 = theirs[b * GOS + gb];
        if (b2 == WALL) continue;
        const uint to = h * PLACES + b2;
        if (then[to] == 0) continue;
        const uint k = kind(gb), at = masks(to);
        const bool first = !(got >> k & 1);
        got |= 1u << k;
        for (uint w = 0; w < WAITS; w++) after[k * WAITS + w] = (first ? 0 : after[k * WAITS + w]) | then[at + w];
    }
    if (got == 0) return;
    reply[id] = 1;
    for (uint w = 0; w < WAITS; w++) {
        uint bits = 0;
        for (uint k = 0; k < 3; k++) bits |= got >> k & 1 ? before(after[k * WAITS + w], k, next) : 0;
        reply[masks(id) + w] = bits;
    }
}

// Which positions of a pair have to be looked at (a few more where the two could get in each other's way); they go on the
// lists, and the pair gets a block of its own.
kernel void turn_plan(device uint* idx [[buffer(0)]], device short* data [[buffer(1)]], constant uint* ours [[buffer(2)]],
                      device const ushort* theirs [[buffer(3)]], constant uchar* next [[buffer(4)]], device const uint* pairs [[buffer(5)]],
                      device const uint2* rows [[buffer(6)]], device const uint* hits [[buffer(7)]], device const uchar* when [[buffer(8)]],
                      device uint* list [[buffer(9)]], device atomic_uint* counts [[buffer(11)]], device const uint* then [[buffer(16)]],
                      device uint* now [[buffer(17)]], device const uint* turned [[buffer(18)]], constant uint* rooms [[buffer(21)]],
                      device const uint* reply [[buffer(22)]], device ushort* sure [[buffer(23)]], constant Look& look [[buffer(30)]],
                      uint id [[thread_position_in_grid]]) {
    now[id] = 0;
    const uint pair = pairs[id];
    if (when[id] > look.tick || pair == NONE) return;
    const uint h = id / PLACES, b = id % PLACES;
    uint act[WAITS], after[3 * WAITS], got = 0;
    bool some = look.changed != 0 && turned[id] != 0;
    for (uint w = 0; w < WAITS; w++) act[w] = some ? turned[masks(id) + w] : 0;
    for (uint ga = 0; ga < GOS; ga++) {
        const uint to = ours[h * GOS + ga];
        if (to == NONE) continue;
        const uint k = kind(ga), mid = (to & 0xFFFF) * PLACES + theirs[((to >> 16) * PLACES + b) * GOS];
        if (reply[mid] != 0) {
            const uint at = masks(mid);
            const bool first = !(got >> k & 1);
            got |= 1u << k;
            for (uint w = 0; w < WAITS; w++) after[k * WAITS + w] = (first ? 0 : after[k * WAITS + w]) | reply[at + w];
        }
        if (pair != 0) {
            const uint2 way = rows[(pair - 1) * GOS + ga];
            uint nr = way.y;
            for (uint bits = way.x; bits != 0; bits &= bits - 1) {
                const uint hit = hits[nr++], p = (hit >> 16) * PLACES + (hit & 0xFFFF);
                if (then[p] == 0) continue;
                some = true;
                const uint kb = kind(ctz(bits));
                for (uint w = 0; w < WAITS; w++) {
                    const uint w2 = next[w * 3 + k];
                    if (w2 != 255) act[w] |= before(then[masks(p) + w2], kb, next);
                }
            }
        }
    }
    if (!some && got == 0) return;
    for (uint k = 0; k < 3; k++) {
        if (!(got >> k & 1)) continue;
        for (uint w = 0; w < WAITS; w++) {
            const uint to = next[w * 3 + k];
            if (to != 255) act[w] |= after[k * WAITS + to];
        }
    }
    uint any = 0;
    for (uint w = 0; w < WAITS; w++) {
        any |= act[w];
        now[masks(id) + w] = 0;
    }
    if (any == 0) return;
    const uint block = idx[id];
    if (block < look.own) {
        const uint mine = look.own + atomic_fetch_add_explicit(&counts[32], 1, memory_order_relaxed);
        if (mine >= look.blocks) return;
        for (uint k = 0; k < BLOCK; k++) {
            data[mine * BLOCK + k] = data[block * BLOCK + k];
            sure[mine * BLOCK + k] = sure[block * BLOCK + k];
        }
        idx[id] = mine;
    }
    for (uint ca = 0; ca < 4; ca++) {
        for (uint cb = 0; cb < 4; cb++) {
            uint n = 0;
            for (uint w = 0; w < WAITS; w++) n += CANS[ca] >> w & 1 ? popcount(act[w] & CANS[cb]) : 0;
            if (n == 0) continue;
            const uint k = KIND_OF[ca * 4 + cb];
            uint at = atomic_fetch_add_explicit(&counts[16 + k], n, memory_order_relaxed);
            if (at + n > rooms[16 + k]) continue;
            at += rooms[k];
            for (uint w = 0; w < WAITS; w++) {
                if (!(CANS[ca] >> w & 1)) continue;
                for (uint bits = act[w] & CANS[cb]; bits != 0; bits &= bits - 1) list[at++] = id << 10 | w << 5 | ctz(bits);
            }
        }
    }
}

// How many groups each list needs (the lists of positions after the 16 of the open ones); the counts begin anew. What did not fit is told.
kernel void turn_groups(device uint* counts [[buffer(11)]], device Groups* groups [[buffer(12)]], constant uint* rooms [[buffer(21)]], constant Look& look [[buffer(30)]],
                        uint id [[thread_position_in_grid]]) {
    const uint n = counts[16 + id], room = rooms[16 + id];
    counts[64 + id] = max(counts[64 + id], n);
    groups[16 + id] = n > room ? Groups{0, 1, 1, 0} : Groups{(n + 63) / 64, 1, 1, n};
    counts[16 + id] = 0;
    counts[48 + id] += n;
}
kernel void turn_rest(device uint* counts [[buffer(11)]], device Groups* groups [[buffer(12)]], uint id [[thread_position_in_grid]]) {
    const uint n = counts[80 + id];
    groups[32 + id] = Groups{(n + 63) / 64, 1, 1, n};
    counts[80 + id] = 0;
    counts[96 + id] += n;
}

struct Spot {
    uint pair, h, b, wa, wb, clash;
};
static inline Spot spot_of(uint x, device const uint* pairs) {
    const uint pair = x >> 10;
    return Spot{pair, pair / PLACES, pair % PLACES, x >> 5 & 31, x & 31, pairs[pair]};
}
static inline short best_on(uint from, uint n, uint w, uint v, device const uint2* hots) {
    for (uint k = from; k < from + n; k++) {
        const uint2 x = hots[k];
        if ((x.x >> w & x.y >> v & 1) != 0) return net_of(x);
    }
    return 0;
}
static inline short2 marks_at(Spot r, device const uint4* starts, device const uint2* hots, device const ushort2* many, uint setups) {
    const ushort2 n = many[r.pair];
    if (all(n == 0)) return 0;
    const uint4 s = starts[r.pair];
    return short2(best_on(s.x, n.x, r.wa, r.wb, hots), best_on(s.z + setups, n.y, r.wb, r.wa, hots));
}

// Where one of the two has no choice, the worth of the positions on a list. Else a first try: the go of ours and the go of theirs
// that settled the position the last time (`sure`) are gone through against all goes of the other. If they still say the
// same, that is the worth; the others go on the list of the rest.
kernel void turn_try(device const uint* idx [[buffer(0)]], device const short* data [[buffer(1)]], constant uint* ours [[buffer(2)]],
                     device const ushort* theirs [[buffer(3)]], constant uchar* next [[buffer(4)]], device const uint* pairs [[buffer(5)]],
                     device const uint2* rows [[buffer(6)]], device const uint* hits [[buffer(7)]], device const uint* list [[buffer(9)]],
                     device atomic_uint* counts [[buffer(11)]], device const Groups* groups [[buffer(12)]],
                     device short* fresh [[buffer(13)]], device const uint4* starts [[buffer(14)]], device const uint2* hots [[buffer(19)]],
                     device const ushort2* many [[buffer(20)]], constant uint* rooms [[buffer(21)]], device const ushort* sure [[buffer(23)]],
                     device uint* rest [[buffer(24)]], constant Look& look [[buffer(30)]], uint id [[thread_position_in_grid]]) {
    const uint from = rooms[look.kind];
    bool open = false;
    if (id < groups[16 + look.kind].n) {
        const Spot r = spot_of(list[from + id], pairs);
        uint va[3], vb[3];
        for (uint k = 0; k < 3; k++) {
            va[k] = next[r.wa * 3 + k] * WAITS;
            vb[k] = next[r.wb * 3 + k];
        }
        const ushort last = CA != 0 && CB != 0 ? sure[idx[r.pair] * BLOCK + r.wa * WAITS + r.wb] : 0;
        const uint sa = last & 0xFF, sb = last >> 8;
        short lo = 32767, hi = -32767;
        if (CB != 0 || CA == 0) {
            const uint wa = va[kind(sa)];
            for (uint j = 0; j < NB; j++) {
                const uint gb = go_b(j);
                if (theirs[r.b * GOS + gb] == WALL) continue;
                lo = min(lo, data[idx[ends_at(sa, gb, r.h, r.b, r.clash, ours, theirs, rows, hits)] * BLOCK + wa + vb[kind(gb)]]);
            }
        }
        if (CA != 0) {
            const uint wb = vb[kind(sb)];
            for (uint i = 0; i < NA; i++) {
                const uint ga = go_a(i);
                if (ours[r.h * GOS + ga] == NONE) continue;
                hi = max(hi, data[idx[ends_at(ga, sb, r.h, r.b, r.clash, ours, theirs, rows, hits)] * BLOCK + va[kind(ga)] + wb]);
            }
        }
        if (CA == 0) hi = lo;
        if (CB == 0) lo = hi;
        const short2 mark = marks_at(r, starts, hots, many, look.setups);
        lo = marked(later(lo), mark);
        hi = marked(later(hi), mark);
        open = lo != hi;
        fresh[from + id] = lo;
    }
    if (CA != 0 && CB != 0) {
        const uint n = simd_sum(uint(open)), mine = simd_prefix_exclusive_sum(uint(open));
        if (n > 0) {
            uint at = 0;
            if (simd_is_first()) at = atomic_fetch_add_explicit(&counts[80 + look.kind], n, memory_order_relaxed);
            at = simd_broadcast_first(at);
            if (open) rest[from + at + mine] = from + id;
        }
    }
}

// The worth of the positions of the rest, all goes against all; those in which both have to mix go on the list of open ones.
kernel void turn_look(device const uint* idx [[buffer(0)]], device const short* data [[buffer(1)]], constant uint* ours [[buffer(2)]],
                      device const ushort* theirs [[buffer(3)]], constant uchar* next [[buffer(4)]], device const uint* pairs [[buffer(5)]],
                      device const uint2* rows [[buffer(6)]], device const uint* hits [[buffer(7)]], device const uint* list [[buffer(9)]],
                      device uint* open [[buffer(10)]], device atomic_uint* counts [[buffer(11)]], device const Groups* groups [[buffer(12)]],
                      device short* fresh [[buffer(13)]], device const uint4* starts [[buffer(14)]], device const uint2* hots [[buffer(19)]],
                      device const ushort2* many [[buffer(20)]], constant uint* rooms [[buffer(21)]], device ushort* sure [[buffer(23)]],
                      device const uint* rest [[buffer(24)]], constant Look& look [[buffer(30)]], uint id [[thread_position_in_grid]]) {
    const uint from = rooms[look.kind];
    bool mixes = false;
    uint k = 0;
    if (id < groups[32 + look.kind].n) {
        k = rest[from + id];
        const Spot r = spot_of(list[k], pairs);
        uint va[3], vb[3];
        for (uint k = 0; k < 3; k++) {
            va[k] = next[r.wa * 3 + k] * WAITS;
            vb[k] = next[r.wb * 3 + k];
        }
        short most[GOS], lo = -32767, hi = 32767;
        bool can[GOS];
        uint sa = 0, sb = 0;
        for (uint j = 0; j < NB; j++) {
            can[j] = theirs[r.b * GOS + go_b(j)] != WALL;
            most[j] = -32767;
        }
        for (uint i = 0; i < NA; i++) {
            const uint ga = go_a(i);
            if (ours[r.h * GOS + ga] == NONE) continue;
            short least = 32767;
            for (uint j = 0; j < NB; j++) {
                if (!can[j]) continue;
                const uint gb = go_b(j);
                const short v = data[idx[ends_at(ga, gb, r.h, r.b, r.clash, ours, theirs, rows, hits)] * BLOCK + va[kind(ga)] + vb[kind(gb)]];
                least = min(least, v);
                most[j] = max(most[j], v);
            }
            if (least > lo) {
                lo = least;
                sa = ga;
            }
        }
        for (uint j = 0; j < NB; j++) {
            if (can[j] && most[j] < hi) {
                hi = most[j];
                sb = go_b(j);
            }
        }
        const short2 mark = marks_at(r, starts, hots, many, look.setups);
        lo = marked(later(lo), mark);
        hi = marked(later(hi), mark);
        mixes = lo < hi;
        sure[idx[r.pair] * BLOCK + r.wa * WAITS + r.wb] = sa | sb << 8;
        fresh[k] = (short)((int(lo) + int(hi)) / 2);
    }
    if (CA != 0 && CB != 0) {
        const uint n = simd_sum(uint(mixes)), mine = simd_prefix_exclusive_sum(uint(mixes));
        if (n > 0) {
            uint at = 0;
            if (simd_is_first()) at = atomic_fetch_add_explicit(&counts[look.kind], n, memory_order_relaxed);
            at = simd_broadcast_first(at);
            if (mixes) open[from + at + mine] = k;
        }
    }
}

template <uint NA_MOST, uint NB_MOST>
[[kernel]] void turn_mix(device const uint* idx [[buffer(0)]], device const short* data [[buffer(1)]], constant uint* ours [[buffer(2)]],
                      device const ushort* theirs [[buffer(3)]], constant uchar* next [[buffer(4)]], device const uint* pairs [[buffer(5)]],
                      device const uint2* rows [[buffer(6)]], device const uint* hits [[buffer(7)]], device const uint* list [[buffer(9)]],
                      device const uint* open [[buffer(10)]], device atomic_uint* counts [[buffer(11)]], device const Groups* groups [[buffer(12)]],
                      device short* fresh [[buffer(13)]], device const uint4* starts [[buffer(14)]], device const uint2* hots [[buffer(19)]],
                      device const ushort2* many [[buffer(20)]], constant uint* rooms [[buffer(21)]], constant Look& look [[buffer(30)]], uint id [[thread_position_in_grid]]) {
    if (id >= groups[look.kind].n) return;
    const uint k = open[rooms[look.kind] + id];
    const Spot r = spot_of(list[k], pairs);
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
        const uint wa = next[r.wa * 3 + kind(ga)] * WAITS;
        for (uint j = 0; j < n; j++) {
            const short v = data[idx[ends_at(ga, gbs[j], r.h, r.b, r.clash, ours, theirs, rows, hits)] * BLOCK + wa + next[r.wb * 3 + kind(gbs[j])]];
            a[m * NB_MOST + j] = v;
            low = min(low, WIDE(v));
            top = max(top, WIDE(v));
        }
        m++;
    }
    const float2 sure = play<NA_MOST, NB_MOST>(a, m, n, low, top);
    atomic_fetch_max_explicit(&counts[112], uint(clamp(sure.y - sure.x, 0.0f, 1e6f) * 16), memory_order_relaxed);
    fresh[k] = marked(later((sure.x + sure.y) * 0.5f), marks_at(r, starts, hots, many, look.setups));
}
#define TURN_MIX(name, m, n) template [[host_name(name)]] [[kernel]] decltype(turn_mix<m, n>) turn_mix<m, n>
TURN_MIX("turn_mix_9_9", 9, 9);
TURN_MIX("turn_mix_9_17", 9, 17);
TURN_MIX("turn_mix_17_9", 17, 9);
TURN_MIX("turn_mix_17_17", 17, 17);

// What came out goes into the table; what is not as before is marked for the tick before.
kernel void turn_put(device const uint* idx [[buffer(0)]], device short* data [[buffer(1)]], device const uint* list [[buffer(9)]],
                     device const Groups* groups [[buffer(12)]], device const short* fresh [[buffer(13)]], device atomic_uint* now [[buffer(17)]],
                     constant uint* rooms [[buffer(21)]], constant Look& look [[buffer(30)]], uint id [[thread_position_in_grid]]) {
    if (id >= groups[16 + look.kind].n) return;
    const uint k = rooms[look.kind] + id, x = list[k], pair = x >> 10, wa = x >> 5 & 31, wb = x & 31;
    const uint at = idx[pair] * BLOCK + wa * WAITS + wb;
    const short v = fresh[k];
    if (data[at] == v) return;
    data[at] = v;
    atomic_store_explicit(&now[pair], 1, memory_order_relaxed);
    atomic_fetch_or_explicit(&now[masks(pair) + wa], 1u << wb, memory_order_relaxed);
}
