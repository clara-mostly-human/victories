// The store moved together on the graphics chip (`gather.rs`; `Waves::make_room` in wave.rs says what stays and is the same on the
// core). What stays is put together in a memory of its own first and then goes back to the front of the store, so that no thread
// writes where another still has to read. The table of children is empty when this begins (`WCfg::round` is a new one).

#define BLOCK 1024u          /* positions that one SIMD group goes through */
#define COUNTS 4096u         /* the last one: that many lines or more */
struct Ask {
    uint value, n, root, most;     // positions in the store; the root; most that stay
    uint most_acts, turn;          // turns that stay at most, in ACT_STEPs; `turn`: only what comes after this pair stays, with
    uint mask, level;              // `mask` over the pair (0: everything)
};
struct Got {
    uint least, m, acts, spare;    // fewest lines of what stays; positions that stay; turns, in ACT_STEPs
    uint args[2][4];               // thread groups of 32: over the positions, over the turns
};
#define GATHER constant WCfg& cfg [[buffer(10)]], device WCount* count [[buffer(11)]], device WNode* nodes [[buffer(14)]], device GPos* pos [[buffer(15)]], device GAct* acts [[buffer(16)]], device WKid* kids [[buffer(17)]], \
    device uint* what [[buffer(0)]], device uint* number [[buffer(1)]], device uint* lines [[buffer(2)]], device uint2* sums [[buffer(3)]], device WNode* nodes2 [[buffer(4)]], device GPos* pos2 [[buffer(5)]], device uint4* acts2 [[buffer(6)]], device uint* place [[buffer(7)]], device Got* got [[buffer(8)]], constant Ask& ask [[buffer(30)]]

#define LIVE 0x80000000u     /* `what`: it lies under the root and has lists; its lines up to COUNTS - 1; from bit 12 its turns, in ACT_STEPs */
#define DEAD 0x40000000u
inline uint steps_of(uint len) { return ((len & 0xffff) + ACT_STEP - 1) / ACT_STEP + ((len >> 16) + ACT_STEP - 1) / ACT_STEP; }

kernel void g_clear(GATHER, uint i [[thread_position_in_grid]]) {
    if (i < 2 * COUNTS) lines[i] = 0;
}
kernel void g_clear_what(GATHER, uint i [[thread_position_in_grid]]) {
    if (i < ask.n) what[i] = 0;
}
// what lies under the root: up from each position until one is known or the root is there. (One before the root in the store is
// not under it: a position comes after the one before it.)
kernel void g_mark(GATHER, uint i [[thread_position_in_grid]]) {
    bool mine = i < ask.n && i >= ask.root;
    uint n = 0, len = 0, up = NONE, pair = 0;
    if (mine) {
        device const WNode& d = nodes[i];
        n = d.n;
        len = d.len;
        up = d.parent;
        pair = d.pair;
        mine = d.grown != 0 && len != 0;
        if (!mine) what[i] = DEAD;
    }
    if (mine && i != ask.root) {
        while (up != ask.root) {
            if (up == NONE || up < ask.root) { mine = false; break; }
            uint known = what[up];
            if (known != 0) { mine = (known & LIVE) != 0; break; }
            pair = nodes[up].pair;
            up = nodes[up].parent;
        }
        if (up == ask.root && mine && (pair & ask.mask) != ask.turn) mine = false;
        if (!mine) what[i] = DEAD;
    }
    uint c = min(n, COUNTS - 1), s = i == ask.root ? 0 : steps_of(len);
    if (mine) what[i] = LIVE | s << 12 | c;
    // (most have few lines: those are counted together)
    EACH for (uint k = 0; k < 8; k++) {
        uint many = simd_sum(uint(mine && c == k)), turns = simd_sum(mine && c == k ? s : 0u);
        if (many != 0 && simd_is_first()) {
            aadd(&lines[2 * k], many);
            aadd(&lines[2 * k + 1], turns);
        }
    }
    if (mine && c >= 8) {
        aadd(&lines[2 * c], 1);
        aadd(&lines[2 * c + 1], s);
    }
}
kernel void g_least(GATHER) {
    uint least = COUNTS, many = 1, turns = 0;
    while (least > 0) {
        uint a = many + lines[2 * least - 2], b = turns + lines[2 * least - 1];
        if (a > ask.most || b > ask.most_acts) break;
        least--;
        many = a;
        turns = b;
    }
    got->least = least;
}
inline bool stays(uint w, uint i, uint least, uint root) { return (w & LIVE) != 0 && ((w & (COUNTS - 1)) >= least || i == root); }
kernel void g_count(GATHER, uint b [[threadgroup_position_in_grid]], uint m [[thread_index_in_simdgroup]]) {
    uint2 sum = uint2(0);
    uint least = got->least;
    for (uint k = 0; k < BLOCK / 32; k++) {
        uint i = b * BLOCK + 32 * k + m, w = i < ask.n && i >= ask.root ? what[i] : 0u;
        if (stays(w, i, least, ask.root)) sum += uint2(1, w >> 12 & 63);
    }
    sum = simd_sum(sum);
    if (m == 0) sums[b] = sum;
}
kernel void g_sum(GATHER, uint m [[thread_index_in_simdgroup]]) {
    uint blocks = (ask.n + BLOCK - 1) / BLOCK;
    uint2 at = uint2(0, 1);  // (0 says "no lists" in the table of children)
    for (uint b = 0; b < blocks; b += 32) {
        uint2 s = b + m < blocks ? sums[b + m] : uint2(0), from = simd_prefix_exclusive_sum(s) + at;
        if (b + m < blocks) sums[b + m] = from;
        at += simd_sum(s);
    }
    if (m == 0) {
        got->m = at.x;
        got->acts = at.y;
        args_to(got->args[0], (at.x + 31) / 32, 1);
        args_to(got->args[1], (at.y + 31) / 32, 1);
    }
}
kernel void g_number(GATHER, uint b [[threadgroup_position_in_grid]], uint m [[thread_index_in_simdgroup]]) {
    uint2 at = sums[b];
    uint least = got->least;
    for (uint k = 0; k < BLOCK / 32; k++) {
        uint i = b * BLOCK + 32 * k + m, w = i < ask.n && i >= ask.root ? what[i] : 0u;
        bool on = stays(w, i, least, ask.root);
        uint2 s = on ? uint2(1, w >> 12 & 63) : uint2(0), to = simd_prefix_exclusive_sum(s) + at;
        at += simd_sum(s);
        if (on) {
            number[i] = to.x;
            place[to.x] = to.y;
            nodes2[to.x] = nodes[i];
        }
    }
}
kernel void g_out(GATHER, uint i [[thread_position_in_grid]]) {
    if (i >= got->m) return;
    WNode d = nodes2[i];
    pos2[i] = pos[d.grown - 1];
    uint to = place[i], old = d.parent;
    if (i != 0) {
        for (uint x = 0; x < 2; x++) {
            uint many = ((x == 0 ? d.len & 0xffff : d.len >> 16) + ACT_STEP - 1) / ACT_STEP;
            device const uint4* from = (device const uint4*)(acts + (size_t)d.at[x] * ACT_STEP);
            for (uint k = 0; k < many; k++) {
                uint4 a[ACT_STEP];
                EACH for (uint e = 0; e < ACT_STEP; e++) a[e] = from[k * ACT_STEP + e];
                EACH for (uint e = 0; e < ACT_STEP; e++) acts2[(size_t)(to + k) * ACT_STEP + e] = a[e];
            }
            nodes2[i].at[x] = to;
            to += many;
        }
    }
    nodes2[i].grown = i + 1;
    nodes2[i].parent = i == 0 ? NONE : number[old];
    nodes2[i].place = NONE;
}
kernel void g_home(GATHER, uint i [[thread_position_in_grid]]) {
    if (i >= got->m) return;
    WNode d = nodes2[i];
    Wave t;
    t.C = &cfg;
    t.kids = kids;
    pos[i] = pos2[i];
    if (i != 0) {
        uint at = add_kid(t, d.parent, d.pair, i, false);
        kids[at].at[0] = (d.pair >> 16) << 24 | d.at[0];
        kids[at].at[1] = (d.pair & 0xffff) << 24 | d.at[1];
        d.place = at;
    }
    nodes[i] = d;
}
kernel void g_turns(GATHER, uint i [[thread_position_in_grid]]) {
    if (i >= got->acts || i == 0) return;
    device uint4* to = (device uint4*)(acts + (size_t)i * ACT_STEP);
    uint4 a[ACT_STEP];
    EACH for (uint e = 0; e < ACT_STEP; e++) a[e] = acts2[(size_t)i * ACT_STEP + e];
    EACH for (uint e = 0; e < ACT_STEP; e++) to[e] = a[e];
}
