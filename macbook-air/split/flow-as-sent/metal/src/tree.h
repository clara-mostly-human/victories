// The search tree and one wave of lines, for the graphics chip (`tree.metal`) and as C++ (`cpu.cpp`).
//
// A wave sends `width` lines down from the root with no result in between, reads the new positions they end at in one
// batch, and counts all results before the next wave. The steps of a wave, each over many items at once:
//   wave_start     one item       how wide, everything back to none
//   wave_fill (l)  a position     how many lines it lets on, and which turns they take  <- the picking rule, `picks`
//   wave_go (l)    a line         on to the next position, or it ends here
//   wave_make      a new position the turns played, the position kept
//   wave_read      a fighter of a new position   the network's inputs
//   (the network)
//   wave_learn     a fighter of a new position   its value and its list of turns, the largest share first
//   wave_back      a line         its result added all the way up
// A position is met at one level only (the tree has no crossings), so one item owns it in `wave_fill` and nothing there
// needs an atomic. Lines that come to a position over its limit are dropped and leave no trace, and so is the second line
// to end at the same new position.

#ifdef __METAL_VERSION__
#define RELAXED memory_order_relaxed
inline uint aadd(device uint* p, uint v) { return atomic_fetch_add_explicit((device atomic_uint*)p, v, RELAXED); }
inline uint amax(device uint* p, uint v) { return atomic_fetch_max_explicit((device atomic_uint*)p, v, RELAXED); }
inline void faddd(device float* p, float v) { atomic_fetch_add_explicit((device atomic_float*)p, v, RELAXED); }
inline bool aclaim(device uint* p, uint v) {
    uint none = 0;
    while (!atomic_compare_exchange_weak_explicit((device atomic_uint*)p, &none, v, RELAXED, RELAXED)) {
        if (none != 0) return false;
    }
    return true;
}
#else
inline uint aadd(uint* p, uint v) { uint o = *p; *p += v; return o; }
inline uint amax(uint* p, uint v) { uint o = *p; if (v > o) *p = v; return o; }
inline void faddd(float* p, float v) { *p += v; }
inline bool aclaim(uint* p, uint v) { if (*p) return false; *p = v; return true; }
#endif

#define NONE 0xffffffffu
#define SEQ_MAX 32    /* most lines of a position picked one after another */
#define LIST_MAX 256  /* longest list a position may have (the root's, with its lead shots) */
#define ROOT_ROOM 160 /* turns the root's lists have room for beyond their own */

struct GAct {
    uint code;
    float prior;
    uint n;
    float w;  // from this fighter's side
};
struct GNode {
    uint parent, pair;  // pair: fighter 0's turn << 16 | fighter 1's
    uint n;             // lines that went on from here
    float w;            // their results for fighter 0, added up
    float v;            // the network's value for fighter 0
    uint acts[2];       // where each list starts
    uint len;           // fighter 0's length | fighter 1's << 16
    uint hi[2];         // no turn at or past this place has been tried
    uint q;             // lines of this wave that came here
    uint place;         // where this wave's picks start | how many lines are let on << 16
    uint weave;         // how the two fighters' picks are put together (`weave`); 0: line by line
    uint result;        // as `GPos::result`
    uint salt;
    uint spare;
};
struct GLine {
    uint node, rank, pair, len, state;
    float value;
};
#define L_LIVE 0
#define L_CAPPED 1
#define L_MET 2
#define L_VALUE 3
#define L_NEW 4
#define L_READ 5
#define L_DEEP 6

struct GCfg {
    float c, even, fpu, cap;
    uint width, first, depth, spare;  // first: lines of the first wave at an empty root
    uint pair_n, seq, max_nodes, max_acts;
    uint hash_mask, claim_mask, root, stop;  // stop: lines through the root after which waves do nothing
};
struct GCount {
    uint wave, n_nodes, n_acts, n_new, n_leaves, wide, lines, capped, met, deep, bad, waves, too_deep, fills, seqs, levels;  // levels: how many the wave under way has steps for
};
// thread groups for each step, in the buffer `args`: 12 numbers a level (fill's groups, items, go's groups, lines, picks
// given out), then make, first, second, third, learn, back, read
#define A_LEVEL 12
#define A_TAIL (81 * A_LEVEL)
#define A_MAKE (A_TAIL)
#define A_FIRST (A_TAIL + 3)
#define A_SECOND (A_TAIL + 6)
#define A_THIRD (A_TAIL + 9)
#define A_LEARN (A_TAIL + 12)
#define A_BACK (A_TAIL + 15)
#define A_READ (A_TAIL + 18)
#define A_ALL (A_TAIL + 21)

struct Tree {
    constant GCfg* C;
    device GCount* N;
    device uint* args;
    device GNode* nodes;
    device GPos* pos;
    device GAct* acts;
    device uint* hash;    // node + 1, 0 none
    device uint* claims;  // the line that makes a new position, stamped with the wave
    device GLine* lines;
    device uint* path;    // depth * 2 a line: node, pair
    device uint* lists;   // items (2 * width), live lines (2 * width), new lines (width), leaves (width)
    device uint* picks;   // 3 * width: fighter 0's, fighter 1's, the position it leads to
};
inline device uint* items_at(thread const Tree& t, uint l) { return t.lists + (l & 1) * t.C->width; }
inline device uint* live_at(thread const Tree& t, uint l) { return t.lists + (2 + (l & 1)) * t.C->width; }
inline device uint* new_at(thread const Tree& t) { return t.lists + 4 * t.C->width; }
inline device uint* leaves_at(thread const Tree& t) { return t.lists + 5 * t.C->width; }

inline uint mix(uint h) {
    h ^= h >> 16;
    h *= 0x7feb352du;
    h ^= h >> 15;
    h *= 0x846ca68bu;
    return h ^ (h >> 16);
}
inline uint key_of(uint node, uint pair) { return mix(node * 0x9e3779b9u ^ mix(pair)); }
// the position the pair of turns leads to from `node`, NONE when it has none yet
inline uint child_of(thread const Tree& t, uint node, uint pair) {
    for (uint h = key_of(node, pair) & t.C->hash_mask;; h = (h + 1) & t.C->hash_mask) {
        uint id = t.hash[h];
        if (id == 0) return NONE;
        if (t.nodes[id - 1].parent == node && t.nodes[id - 1].pair == pair) return id - 1;
    }
}
inline float outcome_of(uint result) { return result == 1 ? 1.0f : (result == 2 ? -1.0f : 0.0f); }
inline uint limit_of(thread const Tree& t, uint n) { return t.C->cap <= 0.0f ? 0xffffu : 1u + (uint)ceil(t.C->cap * (float)n); }

// ---------------------------------------------------------------- the picking rule
//
// `picks` gives the q lines of a position their turns and writes them at `start`. A line under way counts as a visit with
// the result it will likely bring, so that the next line of the same wave knows of it: up to `seq` lines, and at positions
// with few results, one after another with the average of the pair they took; else all at once, each fighter for himself,
// with the average of the turn (the same picks as one after another, but for the slow growth of the root of n), the two
// fighters' picks then woven together.

// the turn the next line takes, by the search's rule. The untried turns come in the order of their shares, so only the
// first of them can win.
inline uint best_turn(device const GAct* a, uint len, uint hi, float c_root, float unseen) {
    float top = -1e30f;
    uint at = 0;
    bool untried = false;
    for (uint i = 0; i < len; i++) {
        uint n = a[i].n;
        if (n == 0) {
            if (!untried) {
                untried = true;
                float u = unseen + c_root * a[i].prior;
                if (u > top) {
                    top = u;
                    at = i;
                }
            }
            if (i >= hi) break;
        } else {
            float u = a[i].w / (float)n + c_root * a[i].prior / (1.0f + (float)n);
            if (u > top) {
                top = u;
                at = i;
            }
        }
    }
    return at;
}

// how many of the next lines each turn gets while its worth stays above `at`, at most q each; their sum
inline uint count_over(device const GAct* a, uint len, uint hi, float c_root, float unseen, float at, uint q, thread ushort* add) {
    uint sum = 0;
    for (uint i = 0; i < len; i++) {
        uint n = a[i].n;
        float d = at - (n > 0 ? a[i].w / (float)n : unseen);
        float k = d > 0.0f ? floor(c_root * a[i].prior / d) - (float)n : (float)q;
        uint m = k <= 0.0f ? 0u : (k >= (float)q ? q : (uint)k);
        add[i] = (ushort)m;
        sum += m;
        if (m == 0 && i >= hi) {
            for (uint j = i + 1; j < len; j++) add[j] = 0;
            break;
        }
    }
    return sum;
}

inline void pick_all(device const GAct* a, uint len, uint hi, float c_root, float unseen, uint q, device uint* out) {
    thread ushort add[LIST_MAX];
    // the worth of the best turn's next line, and one below which there are q lines for sure
    float lo = -1e30f, up = -1e30f;
    for (uint i = 0; i < len; i++) {
        uint n = a[i].n;
        float m = n > 0 ? a[i].w / (float)n : unseen, s = c_root * a[i].prior;
        lo = fmax(lo, m + s / (float)(n + q));
        up = fmax(up, m + s / (float)(n + 1));
        if (n == 0 && i >= hi) break;
    }
    float over = up + 1.0f;
    uint got = 0;
    for (int k = 0; k < 14; k++) {
        float mid = k == 0 ? up : 0.5f * (lo + up);
        uint m = count_over(a, len, hi, c_root, unseen, mid, q, add);
        if (m <= q) {
            over = up = mid;
            got = m;
            if (q - m <= 2) break;
        } else {
            lo = mid;
        }
    }
    got = count_over(a, len, hi, c_root, unseen, over, q, add);
    if (got > q) got = count_over(a, len, hi, c_root, unseen, up + 1.0f, q, add);
    // the few that are left, one after another
    for (; got < q; got++) {
        float top = -1e30f;
        uint at = 0;
        for (uint i = 0; i < len; i++) {
            uint n = a[i].n + add[i];
            float u = (a[i].n > 0 ? a[i].w / (float)a[i].n : unseen) + c_root * a[i].prior / (1.0f + (float)n);
            if (u > top) {
                top = u;
                at = i;
            }
            if (n == 0 && i >= hi) break;
        }
        add[at]++;
    }
    uint k = 0;
    for (uint i = 0; i < len && k < q; i++) {
        for (uint j = add[i]; j > 0 && k < q; j--) out[k++] = i;
    }
}

// one fighter's picks stand in order, turn by turn; a line of rank r takes fighter 0's r-th and fighter 1's at a place of a
// fixed stride through all of them, so that each turn of the one meets the turns of the other in proportion
inline uint weave_of(uint q, uint salt) {
    uint a = (uint)(0.618034f * (float)q) | 1u;
    for (;; a++) {
        uint x = a, y = q;
        while (y != 0) {
            uint r = x % y;
            x = y;
            y = r;
        }
        if (x == 1) break;
    }
    return (a % q == 0 ? 1 : a) | ((salt % q) << 16);
}
inline uint woven(uint weave, uint q, uint r) { return ((weave & 0xffff) * r + (weave >> 16)) % q; }

inline void picks(thread const Tree& t, uint node, uint q, uint start) {
    device GNode& d = t.nodes[node];
    device uint* out0 = t.picks + start;
    device uint* out1 = out0 + t.C->width;
    device uint* kid = out1 + t.C->width;
    device GAct* a0 = t.acts + d.acts[0];
    device GAct* a1 = t.acts + d.acts[1];
    uint n = d.n, len0 = d.len & 0xffff, len1 = d.len >> 16, hi0 = d.hi[0], hi1 = d.hi[1];
    float un0 = d.v - t.C->fpu, un1 = -d.v - t.C->fpu, c = t.C->c;
    d.weave = 0;
    if (q <= t.C->seq || (n < t.C->pair_n && q <= SEQ_MAX)) {
        aadd(&t.N->seqs, 1);
        thread float was0[SEQ_MAX];
        thread float was1[SEQ_MAX];
        for (uint k = 0; k < q; k++) {
            float c_root = c * sqrt((float)max(n + k, 1u));
            uint i = best_turn(a0, len0, hi0, c_root, un0), j = best_turn(a1, len1, hi1, c_root, un1);
            uint to = child_of(t, node, i << 16 | j);
            out0[k] = i;
            out1[k] = j;
            kid[k] = to;
            was0[k] = a0[i].w;
            was1[k] = a1[j].w;
            if (k + 1 == q) break;
            float m0, m1;
            if (to != NONE) {
                m0 = (t.nodes[to].v + t.nodes[to].w) / (float)(1 + t.nodes[to].n);
                m1 = -m0;
            } else {
                m0 = a0[i].n > 0 ? a0[i].w / (float)a0[i].n : un0;
                m1 = a1[j].n > 0 ? a1[j].w / (float)a1[j].n : un1;
            }
            a0[i].w += m0;
            a0[i].n += 1;
            a1[j].w += m1;
            a1[j].n += 1;
        }
        // the lists as they were
        for (uint k = q - 1; k > 0; k--) {
            uint i = out0[k - 1], j = out1[k - 1];
            a0[i].w = was0[k - 1];
            a0[i].n -= 1;
            a1[j].w = was1[k - 1];
            a1[j].n -= 1;
        }
        return;
    }
    float c_root = c * sqrt((float)max(n, 1u) + 0.5f * (float)q);
    pick_all(a0, len0, hi0, c_root, un0, q, out0);
    pick_all(a1, len1, hi1, c_root, un1, q, out1);
    d.weave = weave_of(q, mix(d.salt ^ t.N->wave * 0x9e3779b9u));
}

// ---------------------------------------------------------------- the steps of a wave

// Who makes a new position: of the lines that end at the same place, the one whose stamp is largest. 14 bits of the wave (so
// stamps of earlier waves always lose), 6 of the position's own number, 12 of the line. (The position's number comes from its
// path, not from where it lies, so the same search is made whatever the order the lines ran in.)
#define WAVES_MAX 0x3fffu
inline uint stamp_of(thread const Tree& t, uint key, uint me) { return t.N->wave << 18 | (key >> 26) << 12 | (0xfff - me); }

inline void wave_start(thread const Tree& t, uint levels) {
    device GCount& N = *t.N;
    N.levels = levels;
    device uint* A = t.args;
    uint w = t.C->width, n = t.nodes[t.C->root].n;
    // a young root takes few lines at a time
    uint wide = min(w, max(t.C->first, n / 2));
    if (N.n_nodes + w > t.C->max_nodes || N.n_acts + 2 * TURNS_MAX * w > t.C->max_acts || n >= t.C->stop || N.wave >= WAVES_MAX) wide = 0;
    N.wave += 1;
    N.waves += wide > 0 ? 1 : 0;
    N.wide = wide;
    N.n_new = 0;
    N.n_leaves = 0;
    for (uint l = 0; l <= levels && l < 81; l++) {
        device uint* a = A + l * A_LEVEL;
        a[0] = 0; a[1] = 1; a[2] = 1; a[3] = 0;
        a[4] = 0; a[5] = 1; a[6] = 1; a[7] = 0;
        a[8] = 0;
    }
    if (wide > 0) {
        items_at(t, 0)[0] = t.C->root;
        t.nodes[t.C->root].q = wide;
        A[0] = 1;
        A[3] = 1;
        A[4] = (wide + 31) / 32;
        A[7] = wide;
    }
    for (uint k = 0; k < 7; k++) {
        A[A_TAIL + 3 * k] = 0;
        A[A_TAIL + 3 * k + 1] = 1;
        A[A_TAIL + 3 * k + 2] = 1;
    }
    A[A_FIRST] = H1 / 128; A[A_FIRST + 1] = 0;
    A[A_SECOND] = H2 / 32; A[A_SECOND + 1] = 0;
    A[A_THIRD] = OUT / 24; A[A_THIRD + 1] = 0;
    A[A_BACK] = (wide + 31) / 32;
}

inline void wave_fill(thread const Tree& t, uint l, uint i) {
    device uint* a = t.args + l * A_LEVEL;
    if (i >= a[3]) return;
    uint node = items_at(t, l)[i];
    device GNode& d = t.nodes[node];
    uint q = d.q, most = l == 0 ? q : limit_of(t, d.n);
    d.q = 0;
    if (q > most) q = most;
    uint start = aadd(a + 8, q);
    d.place = start | (q << 16);
    aadd(&t.N->fills, 1);
    picks(t, node, q, start);
}

inline void wave_go(thread const Tree& t, uint l, uint i) {
    device uint* a = t.args + l * A_LEVEL;
    if (i >= a[7]) return;
    uint me = l == 0 ? i : live_at(t, l)[i];
    device GLine& L = t.lines[me];
    uint node = l == 0 ? t.C->root : L.node, rank = l == 0 ? i : L.rank;
    device const GNode& d = t.nodes[node];
    uint start = d.place & 0xffff, q = d.place >> 16, w = t.C->width;
    // (the limit is the same number that sent the line on, so rank < q)
    uint i0 = t.picks[start + rank], i1, to, pair;
    if (d.weave == 0) {
        i1 = t.picks[w + start + rank];
        pair = i0 << 16 | i1;
        to = t.picks[2 * w + start + rank];
    } else {
        i1 = t.picks[w + start + woven(d.weave, q, rank)];
        pair = i0 << 16 | i1;
        to = child_of(t, node, pair);
    }
    t.path[(me * t.C->depth + l) * 2] = node;
    t.path[(me * t.C->depth + l) * 2 + 1] = pair;
    L.len = l + 1;
    L.pair = pair;
    if (to == NONE) {
        L.node = node;
        L.state = L_NEW;
        uint key = mix(d.salt ^ mix(pair + 1u));
        amax(t.claims + (key & t.C->claim_mask), stamp_of(t, key, me));
        uint k = aadd(&t.N->n_new, 1);
        new_at(t)[k] = me;
        if (k % 32 == 0) aadd(t.args + A_MAKE, 1);
        return;
    }
    device GNode& c = t.nodes[to];
    L.node = to;
    if (c.result != 0 || l + 1 >= t.C->depth) {
        L.state = L_VALUE;
        L.value = c.result != 0 ? outcome_of(c.result) : c.v;
        return;
    }
    if (l + 1 >= t.N->levels) {
        L.state = L_DEEP;
        aadd(&t.N->too_deep, 1);
        return;
    }
    uint r = aadd(&c.q, 1);
    if (r >= limit_of(t, c.n)) {
        L.state = L_CAPPED;
        aadd(&t.N->capped, 1);
        return;
    }
    L.state = L_LIVE;
    L.rank = r;
    device uint* b = a + A_LEVEL;
    if (r == 0) {
        uint k = aadd(b + 3, 1);
        items_at(t, l + 1)[k] = to;
        if (k % 32 == 0) aadd(b, 1);
    }
    uint k = aadd(b + 7, 1);
    live_at(t, l + 1)[k] = me;
    if (k % 32 == 0) aadd(b + 4, 1);
}

// a new position joins the batch the network reads
inline void to_read(thread const Tree& t, uint id) {
    uint k = aadd(&t.N->n_leaves, 1);
    leaves_at(t)[k] = id;
    aadd(t.args + A_LEARN, 2);
    if (k % 2 == 0) aadd(t.args + A_FIRST + 1, 1);
    if (k % 16 == 0) {
        aadd(t.args + A_SECOND + 1, 1);
        aadd(t.args + A_THIRD + 1, 1);
        aadd(t.args + A_READ, 1);
    }
}
inline void wave_read(thread const Tree& t, thread const World& c, uint v, device ushort* idx, device float* val, device ushort* cnt) {
    if (v / 2 >= t.N->n_leaves) return;
    GPos s = t.pos[leaves_at(t)[v / 2]];
    cnt[v] = (ushort)encode(c, s, (int)(v & 1), idx + v * CAPIN, val + v * CAPIN);
}
inline void new_node(device GNode& d, uint parent, uint pair, uint result, uint salt) {
    d.parent = parent;
    d.pair = pair;
    d.n = 0;
    d.w = 0.0f;
    d.v = outcome_of(result);
    d.acts[0] = d.acts[1] = 0;
    d.len = 0;
    d.hi[0] = d.hi[1] = 0;
    d.q = 0;
    d.place = d.weave = 0;
    d.result = result;
    d.salt = salt;
    d.spare = 0;
}

inline void wave_make(thread const Tree& t, thread const World& c, uint i) {
    if (i >= t.N->n_new) return;
    uint me = new_at(t)[i];
    device GLine& L = t.lines[me];
    uint node = L.node, pair = L.pair, key = key_of(node, pair), own = mix(t.nodes[node].salt ^ mix(pair + 1u));
    if (t.claims[own & t.C->claim_mask] != stamp_of(t, own, me)) {
        L.state = L_MET;
        aadd(&t.N->met, 1);
        return;
    }
    uint id = aadd(&t.N->n_nodes, 1);
    GPos s = t.pos[node];
    uint c0 = t.acts[t.nodes[node].acts[0] + (pair >> 16)].code, c1 = t.acts[t.nodes[node].acts[1] + (pair & 0xffff)].code;
    step(c, s, c0, c1);
    if (s.flags != 0) aadd(&t.N->bad, 1);
    t.pos[id] = s;
    new_node(t.nodes[id], node, pair, s.result, mix(t.nodes[node].salt ^ mix(c0) ^ mix(c1 + 0x51ed270bu)));
    for (uint h = key & t.C->hash_mask; !aclaim(t.hash + h, id + 1); h = (h + 1) & t.C->hash_mask) {}
    L.node = id;
    if (s.result != 0) {
        L.state = L_VALUE;
        L.value = outcome_of(s.result);
        return;
    }
    L.state = L_READ;
    to_read(t, id);
}

inline uint list_starts(thread const Tree& t, uint id, uint f, uint n) {
    device GNode& d = t.nodes[id];
    uint at = aadd(&t.N->n_acts, id == t.C->root ? n + ROOT_ROOM : n);
    d.acts[f] = at;
    aadd(&d.len, f == 0 ? n : n << 16);
    return at;
}
inline void new_act(device GAct& a, uint code, float prior) {
    a.code = code;
    a.prior = prior;
    a.n = 0;
    a.w = 0.0f;
}
// (one item here, and on the graphics chip a SIMD group, `w_learn` in `tree.metal`)
inline void wave_learn(thread const Tree& t, thread const World& c, constant GAims& aim, device const float* out, uint v) {
    uint k = v / 2, f = v & 1;
    if (k >= t.N->n_leaves) return;
    uint id = leaves_at(t)[k];
    device GNode& d = t.nodes[id];
    if (f == 0) d.v = tanh((out[v * OUT] - out[(v + 1) * OUT]) * 0.5f);
    GPos s = t.pos[id];
    thread uint code[TURNS_MAX];
    thread float prior[TURNS_MAX];
    uint n = (uint)turns(c, s, (int)f, aim, code);
    shares(out + v * OUT + 1, t.C->even, (int)n, code, prior);
    uint at = list_starts(t, id, f, n);
    for (uint i = 0; i < n; i++) new_act(t.acts[at + i], code[i], prior[i]);
}

inline void wave_back(thread const Tree& t, uint me) {
    if (me >= t.N->wide) return;
    device const GLine& L = t.lines[me];
    float v;
    if (L.state == L_VALUE) {
        v = L.value;
    } else if (L.state == L_READ) {
        v = t.nodes[L.node].v;
    } else {
        return;
    }
    uint len = L.len;
    for (uint l = 0; l < len; l++) {
        device GNode& d = t.nodes[t.path[(me * t.C->depth + l) * 2]];
        uint pair = t.path[(me * t.C->depth + l) * 2 + 1], i0 = pair >> 16, i1 = pair & 0xffff;
        device GAct& a = t.acts[d.acts[0] + i0];
        device GAct& b = t.acts[d.acts[1] + i1];
        aadd(&d.n, 1);
        faddd(&d.w, v);
        aadd(&a.n, 1);
        faddd(&a.w, v);
        aadd(&b.n, 1);
        faddd(&b.w, -v);
        if (d.hi[0] <= i0) amax(&d.hi[0], i0 + 1);
        if (d.hi[1] <= i1) amax(&d.hi[1], i1 + 1);
    }
    aadd(&t.N->lines, 1);
    amax(&t.N->deep, len);
}

// a new root: its position is in place already; `wave_read` and the network read it alone, then `wave_learn` makes its lists
inline void plant(thread const Tree& t) {
    uint root = t.C->root;
    new_node(t.nodes[root], NONE, 0, t.pos[root].result, mix((uint)t.pos[root].tick + 77u));
    t.N->n_leaves = 0;
    device uint* A = t.args;
    A[A_FIRST] = H1 / 128; A[A_FIRST + 1] = 0; A[A_FIRST + 2] = 1;
    A[A_SECOND] = H2 / 32; A[A_SECOND + 1] = 0; A[A_SECOND + 2] = 1;
    A[A_THIRD] = OUT / 24; A[A_THIRD + 1] = 0; A[A_THIRD + 2] = 1;
    A[A_LEARN] = 0; A[A_LEARN + 1] = 1; A[A_LEARN + 2] = 1;
    A[A_READ] = 0; A[A_READ + 1] = 1; A[A_READ + 2] = 1;
    to_read(t, root);
}
