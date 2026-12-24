// The searches of `forest.h` on the processor: the same functions as the graphics chip's kernels, one item after another. For tests, on any
// machine. Where a step is shared out among threads its counts are real atomic ones.
#ifdef __APPLE__
typedef unsigned long ulong;
#endif
#include <algorithm>
#include <cmath>
#include <cstddef>
#include <cstdint>
#include <cstring>
#include <thread>
#include <vector>
typedef std::thread Worker;  // (`thread` is a word of Metal's below)
// (the live search has its own of some of these names: neither may get the other's)
namespace {
#include "gs.h"
#define OUT 72
struct uint4 {
    uint x, y, z, w;
    uint4() {}
    explicit uint4(uint v) : x(v), y(v), z(v), w(v) {}
};
template <> inline float as_type<float>(float v) { return v; }
template <class T> static inline T as_type(uint v) { T x; memcpy(&x, &v, 4); return x; }
static inline uint aadd(uint* p, uint v) { return __atomic_fetch_add(p, v, __ATOMIC_RELAXED); }
static inline uint aswap(uint* p, uint v) { return __atomic_exchange_n(p, v, __ATOMIC_RELAXED); }
static inline void faddd(float* p, float v) {
    uint o = __atomic_load_n((uint*)p, __ATOMIC_RELAXED);
    for (;;) {
        float f;
        memcpy(&f, &o, 4);
        f += v;
        uint n;
        memcpy(&n, &f, 4);
        if (__atomic_compare_exchange_n((uint*)p, &o, n, true, __ATOMIC_RELAXED, __ATOMIC_RELAXED)) return;
    }
}
static inline uint mulhi(uint a, uint b) { return (uint)((uint64_t)a * b >> 32); }
#include "lanes.h"
#define ONE_LANE
static inline uint from_one(uint v) { return v; }
static inline uint4 from_one(uint4 v) { return v; }
#define NETS 8
struct GFresh { uint now, n, had, lists; };  // (as in net.metal)
struct GSeen { uint a, b, row, view; };
#define H2 256
#include "tree.h"
static inline void row_put(GRow* to, GRow* too, const float* from) {
    float top = -1e30f;
    for (uint i = 0; i < KINDS; i++) top = std::max(top, from[1 + i]);
    memset(to + 4 + KINDS, 0, WAYS);
    for (uint i = 0; i < KINDS; i++) {
        uint b = (uint)std::min(sqrtf(top - from[1 + i]) * BELOW + 0.5f, 1023.0f);
        to[4 + i] = (uchar)(b >> 2);
        to[4 + KINDS + i / 4] |= (uchar)((b & 3) << 2 * (i & 3));
    }
    memcpy(to, from, 4);
    memcpy(too, to, ROW);
}
static inline void row_copy(GRow* to, const GRow* from) { memcpy(to, from, ROW); }
static inline float row_kind(const GRow* r, uint k) { float b = (float)((uint)r[4 + k] << 2 | (r[4 + KINDS + k / 4] >> 2 * (k & 3) & 3)) * (1.0f / BELOW); return -b * b; }
static inline float row_score(const GRow* r) { float v; memcpy(&v, r, 4); return v; }
#include "forest.h"
}

struct Tables {  // (as `RawTables` in lib.rs)
    const GRules* R;
    const uchar* walls;
    const uint* free;
    const uchar* los;
    const ulong* near7;
    const GSweep* sweeps;
    const GDir* dirs;
    const schar* reach;
    const schar* bounce;
    int sums;
};
static World world(const Tables* t) { return World{t->R, t->walls, t->free, t->los, t->near7, t->sweeps, t->dirs, t->reach, t->bounce, t->sums != 0}; }

// The whole list of fighter `x` at a position, from what the network said of it. Returns how many turns.
static uint list_of(const World& c, const GPos& s, uint x, const GAims& aim, const GRow* row, float even, uint* code, float* prior) {
    int n = turns(c, s, (int)x, aim, code);
    float said[KINDS];
    for (uint k = 0; k < KINDS; k++) said[k] = row_kind(row, k);
    shares(said, even, ways_out(c, s, (int)x, aim), n, code, prior);
    return (uint)n;
}
static void f_lists(const Forest& w, const World& c, uint g) {
    if (g / 2 >= w.N->n_growing) return;
    const FLine& L = w.lines[w.grow[g / 2]];
    uint x = g & 1, node = L.node, from, to;
    if (L.state == L_WIDE && (L.pair >> x & 1) == 0) return;
    Grove t = grove(w, L.slot);
    FNode& d = t.nodes[node];
    const GPos& s = t.pos[d.grown - 1];
    uint code[TURNS_MAX];
    float prior[TURNS_MAX];
    uint n = list_of(c, s, x, w.told[L.slot].aim, t.rows + (size_t)(2 * node + x) * ROW, w.A->even, code, prior);
    uint at = aadd(&t.T->acts, room_of(L, x, n, from, to));
    for (uint i = from; i < to; i++) new_act(t.acts[at * ACT_STEP + i - from], code[i], prior[i]);
    lists_at(d, L, x, n, at);
}

template <class F> static void each(uint many, uint threads, F body) {
    if (threads < 2) {
        for (uint i = 0; i < many; i++) body(i);
        return;
    }
    uint next = 0;
    auto work = [&] { for (uint i; (i = aadd(&next, 32)) < many;) for (uint k = i; k < i + 32 && k < many; k++) body(k); };
    std::vector<Worker> all;
    for (uint k = 1; k < threads; k++) all.emplace_back(work);
    work();
    for (auto& a : all) a.join();
}

extern "C" {
unsigned fo_sizes(int k) {
    const unsigned z[] = {sizeof(GPos), sizeof(GF), sizeof(GShot), sizeof(GArea), sizeof(GRules), sizeof(GAims), sizeof(FNode), sizeof(FTree), sizeof(FAsk), sizeof(FCount), sizeof(FBoard), sizeof(GFresh), sizeof(GSeen), SC_ALL, ROW, TURNS_MAX, LINES_MOST, LISTS_ROOM, UNIT, PAIRS_MOST, NETS};
    return k < (int)(sizeof z / sizeof z[0]) ? z[k] : 0;
}
uint fo_list(const Tables* t, const GPos* s, uint x, const GAims* aim, const GRow* row, float even, uint* code, float* prior) { return list_of(world(t), *s, x, *aim, row, even, code, prior); }
struct At {  // (as `RawAt` in forest.rs)
    FCount* N;
    GFresh* fresh;
    GSeen* seen;
    char* store;
    FTree* trees;
    const FPlace* table;
    GRow* ring;
    FBoard* boards;
    const GPos* asked;
    const uint* asked_view;
    GRow* answers;
    char* own;
    ushort* idx;
    float* val;
    ushort* cnt;
};
static Forest forest_at(const At* a, const FAsk* ask) {
    char* o = a->own;
    return Forest{ask, a->N, a->fresh, a->seen, a->store, a->trees, a->trees, a->table, a->ring, a->boards, a->asked, a->asked_view, a->answers, (FLine*)(o + SC_LINES), (FStep*)(o + SC_TAILS), (uint*)(o + SC_LEAF), (uint*)(o + SC_GROW), (GPos*)(o + SC_POS), (uint*)(o + SC_ROW)};
}
// a wave as far as the network
void fo_down(const Tables* tab, const At* at, const FAsk* ask, unsigned threads) {
    Forest w = forest_at(at, ask);
    World c = world(tab);
    each(ask->trees, threads, [&](uint g) { f_walk(w, g, 0); });
    f_next(w);
    each(w.N->n_growing, threads, [&](uint i) { f_grow(w, c, i); });
    each(2 * w.N->n_growing, threads, [&](uint g) { f_lists(w, c, g); });
    each(w.N->n_leaves, threads, [&](uint i) {
        f_leaf(w, c, i);
        for (uint x = 0; x < 2; x++) f_read(w, c, 2 * i + x, at->idx, at->val, at->cnt);
    });
}
// and what is left once that has read the new boards (`out`: its numbers, OUT a board)
void fo_up(const At* at, const FAsk* ask, const float* out, unsigned threads) {
    Forest w = forest_at(at, ask);
    each(ask->trees * ask->k, threads, [&](uint i) { f_back(w, out, i); });
    for (uint i = 0; i < ask->reads; i++) f_answer(w, out, i);
}
}
