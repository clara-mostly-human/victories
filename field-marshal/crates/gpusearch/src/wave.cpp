// The search in waves on the processor (`wave.h`): the same functions as the graphics chip's kernels, one item after another.
// For tests, and for games on machines without the chip.
#ifdef __APPLE__
typedef unsigned long ulong;
#endif
#include <algorithm>
#include <cmath>
#include <cstddef>
#include <cstdint>
#include <cstring>
#include <vector>
#include "gs.h"
#define OUT 72
#include "tree.h"
struct uint4 {
    uint x, y, z, w;
    uint4() {}
    explicit uint4(uint v) : x(v), y(v), z(v), w(v) {}
};
struct float4 { float x, y, z, w; };
static inline float4 as_floats(uint4 v) { float4 r; memcpy(&r, &v, 16); return r; }
template <> inline float as_type<float>(float v) { return v; }
template <class T> static inline T as_type(uint v) { T x; memcpy(&x, &v, 4); return x; }
static inline uint amax(uint* p, uint v) { uint o = *p; if (v > o) *p = v; return o; }
static inline uint aswap(uint* p, uint v) { uint o = *p; *p = v; return o; }
static inline bool acas(uint* p, uint& was, uint v) { if (*p != was) { was = *p; return false; } *p = v; return true; }
static inline void faddd(float* p, float v) { *p += v; }
#include "lanes.h"
#define ONE_LANE
static inline uint from_one(uint v) { return v; }
typedef float GRow;
static inline void row_put(GRow* to, const float* from) { memcpy(to, from, OUT * sizeof(float)); }
static inline float row_score(const GRow* r) { return r[0]; }
struct GFresh { uint now, n, had, lists; };
struct GSeen { uint a, b, row, view; };
extern "C" { uint gs_wave_h2 = 256, gs_wave_salt = 0; }
#define H2 gs_wave_h2
#define SALT gs_wave_salt
#define ITEM_BITS 12
#include "wave.h"

struct Tables {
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

// the first position of all is in `pos[0]` and `nodes[0]`: it goes through the network, and gets its lists
static void wave_plant(const Wave& t) {
    WCount& N = *t.N;
    N.rows += t.fresh->n + min(N.away, N.may);
    N.now += 1;
    N.away = N.may = 0;
    *t.fresh = GFresh{N.now, 0, 0, 0};
    memset(N.args, 0, sizeof N.args);
    N.lines_now = N.leaves = N.growing = 1;
    WLine L;
    memset(&L, 0, sizeof L);
    L.item = NONE;
    L.state = L_GROW;
    L.leaf = 1;
    t.lines[0] = L;
    t.leaf[0] = t.grow[0] = 0;
    t.leaf_pos[0] = t.pos[0];
    t.leaf_row[0] = 0;
}
// SIMD group `g`: the lists of fighter `g & 1` at a position that a second line came to
static void wave_lists(const Wave& t, const World& c, const GAims& aim, uint g) {
    uint x = g & 1;
    if (g / 2 >= t.N->growing) return;
    uint node = t.lines[t.grow[g / 2]].node, code[TURNS_MAX];
    float prior[TURNS_MAX];
    WNode& d = t.nodes[node];
    int n = turns(c, t.pos[d.grown - 1], (int)x, aim, code);
    shares(t.rows + (size_t)(d.at[x] & (t.C->ring - 1)) * OUT + 1, t.C->even, n, code, prior);
    uint at = aadd(&t.N->acts, ((uint)n + ACT_STEP - 1) / ACT_STEP);
    for (int i = 0; i < n; i++) new_act(t.acts[at * ACT_STEP + i], code[i], prior[i]);
    lists_at(t, node, x, at, (uint)n);
}

extern "C" {
unsigned gs_wave_sizes(int k) {
    const unsigned z[16] = {sizeof(WNode), sizeof(WKid), sizeof(WBoard), sizeof(WCfg), sizeof(WAsk), sizeof(WCount), WMAX, SC_ALL, LEVELS, A_ALL, sizeof(GFresh), sizeof(GRow) * OUT, sizeof(WAway), PLACES_, PLACE_VIEWS, PLACES_MOST};
    return z[k];
}
struct WaveAt {  // (as `RawWave` in wave.rs)
    WCfg* C;
    WCount* N;
    WNode* nodes;
    GPos* pos;
    GAct* acts;
    WKid* kids;
    WBoard* boards;
    GRow* rows;
    GFresh* fresh;
    GSeen* seen;
    WAway* away;
    uint* filled;
    char* scratch;
    // (the processor's own network reads these: what each new board is told, and which boards are new)
    ushort* idx;
    float* val;
    ushort* cnt;
};
static Wave wave_at(const WaveAt* w, const WAsk* a) {
    char* s = w->scratch;
    return Wave{w->C, a, w->N, w->nodes, w->pos, w->acts, w->kids, w->boards, w->rows, w->fresh, w->seen, w->away, w->filled, (WItem*)(s + SC_ITEMS), (WSum*)(s + SC_SUMS), (WLine*)(s + SC_LINES), (WStep*)(s + SC_TAILS), (uint*)(s + SC_LEAF), (uint*)(s + SC_GROW), (GPos*)(s + SC_POS), (uint*)(s + SC_ROW), (uint*)(s + SC_AWAY)};
}
// The items of a step, in the order they come or, with `mixed`, in another one each time: nothing may hang on it.
struct Order {
    uint n, step, at;
    Order(uint n, uint& mixed) : n(n), step(1), at(0) {
        if (mixed == 0 || n < 3) return;
        mixed = mixed * 1664525u + 1013904223u;
        at = (mixed >> 8) % n;
        step = 1 + (mixed >> 4) % (n - 1);
        for (;; step = step % (n - 1) + 1) {
            uint a = step, b = n;
            while (b) { uint r = a % b; a = b; b = r; }
            if (a == 1) break;
        }
    }
    uint operator()(uint i) const { return (uint)(((unsigned long long)i * step + at) % n); }
};
#define ALL(many, body) { Order o_((many), *mixed); for (uint i_ = 0; i_ < o_.n; i_++) { uint i = o_(i_); body; } }
// where a board that goes to the Neural Engine stands there; its view, NONE: there is none
unsigned gs_wave_view(const WaveAt* at, const WAsk* a, uint i) {
    Wave t = wave_at(at, a);
    uint v = NONE;
    wave_send(t, i, v);
    return v;
}
// the Neural Engine's answers `y`, OUT a board, in the places to be emptied
static void answers(const Wave& t, const float* y, uint* mixed) {
    ALL(t.A->late * PLACE_VIEWS, {
        WAway w;
        uint k;
        if (late_at(t, i, w, k)) {
            row_put(t.rows + (size_t)(w.row & (t.C->ring - 1)) * OUT, y + k * OUT);
            wave_late(t, w);
        }
    });
    ALL(t.A->late * PLACE_VIEWS, wave_mend(t, i));
}
// a wave as far as the network; `plant`: the first position of all instead
void gs_wave_down(const Tables* w, const WaveAt* at, const WAsk* a, int plant, const float* y, uint* mixed) {
    Wave t = wave_at(at, a);
    World c = world(w);
    WCount& N = *t.N;
    if (plant) {
        wave_plant(t);
        for (uint v = 0; v < 2; v++) wave_read(t, c, v, at->idx, at->val, at->cnt);
        return;
    }
    wave_open(t);
    answers(t, y, mixed);
    for (uint l = 0; l < LEVELS; l++) ALL(N.args[A_SPLIT + l][0], wave_split(t, l, i, 0));
    ALL(32 * N.args[A_WALK][0], wave_walk(t, i));
}
// between the two: the positions that get their lists, the turns played, what the network is told
void gs_wave_leaves(const Tables* w, const WaveAt* at, const WAsk* a, const GAims* aim, uint* mixed) {
    Wave t = wave_at(at, a);
    World c = world(w);
    WCount& N = *t.N;
    ALL(32 * N.args[A_GROW][0], wave_grow(t, c, i));
    ALL(N.args[A_LISTS][0], wave_lists(t, c, *aim, i));
    ALL(32 * N.args[A_LEAF][0], wave_leaf(t, c, i));
    ALL(32 * N.args[A_READ][0], wave_read(t, c, i, at->idx, at->val, at->cnt));
}
// `out`: the network's numbers for the new boards, OUT a board
void gs_wave_up(const Tables* w, const WaveAt* at, const WAsk* a, const GAims* aim, int plant, const float* out, uint* mixed) {
    Wave t = wave_at(at, a);
    World c = world(w);
    WCount& N = *t.N;
    if (plant) {
        for (uint r = 0; r < t.fresh->n; r++) wave_learn(t, out, r);
        wave_back(t, 0);
        wave_lists(t, c, *aim, 0);
        wave_lists(t, c, *aim, 1);
        return;
    }
    ALL(32 * N.args[A_LEARN][0], wave_learn(t, out, i));
    ALL(32 * N.args[A_BACK][0], wave_back(t, i));
    for (uint l = LEVELS; l-- > 0;) ALL(32 * N.args[A_UP + l][0], wave_up(t, l, i));
}
}
