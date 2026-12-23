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
#include <thread>
#include <vector>
typedef std::thread Worker;  // (`thread` is a word of Metal's below)
#include "gs.h"
#define OUT 72
#define aadd aadd_alone
#include "tree.h"
#undef aadd
struct uint4 {
    uint x, y, z, w;
    uint4() {}
    explicit uint4(uint v) : x(v), y(v), z(v), w(v) {}
};
struct float4 { float x, y, z, w; };
static inline float4 as_floats(uint4 v) { float4 r; memcpy(&r, &v, 16); return r; }
template <> inline float as_type<float>(float v) { return v; }
template <class T> static inline T as_type(uint v) { T x; memcpy(&x, &v, 4); return x; }
// (real ones: a step may be shared out among threads here too, see `each`)
static inline uint aload(const uint* p) { return __atomic_load_n(p, __ATOMIC_RELAXED); }
static inline void astore(uint* p, uint v) { __atomic_store_n(p, v, __ATOMIC_RELAXED); }
static inline uint aadd(uint* p, uint v) { return __atomic_fetch_add(p, v, __ATOMIC_RELAXED); }
static inline uint aswap(uint* p, uint v) { return __atomic_exchange_n(p, v, __ATOMIC_RELAXED); }
static inline bool acas(uint* p, uint& was, uint v) { return __atomic_compare_exchange_n(p, &was, v, true, __ATOMIC_RELAXED, __ATOMIC_RELAXED); }
static inline uint amax(uint* p, uint v) { uint o = aload(p); while (v > o && !acas(p, o, v)) {} return o; }
static inline void faddd(float* p, float v) {
    uint o = aload((uint*)p);
    for (;;) {
        float f;
        memcpy(&f, &o, 4);
        f += v;
        uint n;
        memcpy(&n, &f, 4);
        if (acas((uint*)p, o, n)) return;
    }
}
#define FENCE __atomic_thread_fence(__ATOMIC_SEQ_CST)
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
#define WAVE_BITS 13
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
    N.now = t.A->now;
    N.begun += 1;
    N.away = N.may = 0;
    *t.fresh = GFresh{N.now, 0, 0, 0};
    memset(t.O, 0, sizeof *t.O);
    t.O->lines_now = t.O->leaves = t.O->growing = 1;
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
// SIMD group `g`: a position that a second line came to, and one fighter's list there
static void wave_lists(const Wave& t, const World& c, const GAims& aim, uint g) {
    if (g / 2 >= t.O->growing) return;
    uint x = g & 1, node = t.lines[t.grow[g / 2]].node;
    WNode& d = t.nodes[node];
    uint code[TURNS_MAX];
    float prior[TURNS_MAX];
    const GPos& s = t.pos[d.grown - 1];
    int n = turns(c, s, (int)x, aim, code);
    shares(t.rows + (size_t)(d.at[x] & (t.C->ring - 1)) * OUT + 1, t.C->even, ways_out(c, s, (int)x, aim), n, code, prior);
    uint at = aadd(&t.N->acts, ((uint)n + ACT_STEP - 1) / ACT_STEP);
    for (int i = 0; i < n; i++) new_act(t.acts[at * ACT_STEP + i], code[i], prior[i]);
    lists_at(t, g / 2, x, at, (uint)n);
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
// `how`: 0 or the number that mixes the order, and how many threads share a step
template <class F> static void each(uint many, uint* how, F body) {
    Order o(many, how[0]);
    if (how[1] < 2) {
        for (uint i = 0; i < o.n; i++) body(o(i));
        return;
    }
    uint next = 0;
    auto work = [&] { for (uint i; (i = aadd(&next, 1)) < o.n;) body(o(i)); };
    std::vector<Worker> all;
    for (uint k = 1; k < how[1]; k++) all.emplace_back(work);
    work();
    for (auto& a : all) a.join();
}

extern "C" {
unsigned gs_wave_sizes(int k) {
    const unsigned z[16] = {sizeof(WNode), sizeof(WKid), sizeof(WBoard), sizeof(WCfg), sizeof(WAsk), sizeof(WCount), WMAX, 2 * SC_ALL, WAVE_BITS, A_ALL, sizeof(GFresh), sizeof(GRow) * OUT, sizeof(WAway), PLACES_, PLACE_VIEWS, PLACES_MOST};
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
    char* s = w->scratch + (a->now & 1) * SC_ALL;
    return Wave{w->C, a, w->N, &w->N->own[a->now & 1], w->nodes, w->pos, w->acts, w->kids, w->boards, w->rows, w->fresh, w->seen, w->away, w->filled, (WItem*)(s + SC_ITEMS), (WSum*)(s + SC_SUMS), (uint*)(s + SC_TODO), (WLine*)(s + SC_LINES), (WStep*)(s + SC_TAILS), (uint*)(s + SC_LEAF), (uint*)(s + SC_GROW), (uint*)(s + SC_LISTED), (GPos*)(s + SC_POS), (uint*)(s + SC_ROW), (uint*)(s + SC_AWAY)};
}
// where a board that goes to the Neural Engine stands there; its view, NONE: there is none
unsigned gs_wave_view(const WaveAt* at, const WAsk* a, uint i) {
    Wave t = wave_at(at, a);
    uint v = NONE;
    wave_send(t, i, v);
    return v;
}
// The first position of all, as far as the network, and what is left once that has read it (`out`: its numbers, OUT a board).
void gs_wave_plant(const Tables* w, const WaveAt* at, const WAsk* a, const GAims* aim, const float* out) {
    Wave t = wave_at(at, a);
    World c = world(w);
    if (out == nullptr) {
        wave_plant(t);
        for (uint v = 0; v < 2; v++) wave_read(t, c, v, at->idx, at->val, at->cnt);
        return;
    }
    wave_back(t, out, 0);
    for (uint x = 0; x < 2; x++) wave_lists(t, c, *aim, x);
    wave_show(t, 0);
}
// A step (`Do` in wave.rs) of the wave that `a` says, but for the network's. `y`: the Neural Engine's numbers, OUT a board of its places.
static void step_of(const Tables* w, const WaveAt* at, WAsk a, const GAims* aim, uint what, uint level, const float* out, const float* y, uint* how) {
    a.level = level;
    Wave t = wave_at(at, &a);
    World c = world(w);
    auto groups = [&](uint k) { return t.O->args[k][0]; };
    switch (what) {
    case 0: each(a.late * PLACE_VIEWS, how, [&](uint i) {
            WAway b;
            uint k;
            if (!late_at(t, i, b, k)) return;
            row_put(t.rows + (size_t)(b.row & (t.C->ring - 1)) * OUT, y + k * OUT);
            wave_late(t, b);
        }); break;
    case 1: each(a.late * PLACE_VIEWS, how, [&](uint i) { wave_mend(t, i); }); break;
    case 2: wave_open(t); break;
    case 3: each(groups(A_SPLIT + level), how, [&](uint g) { wave_split(t, g, 0); }); break;
    case 4: each(32 * groups(A_WALK), how, [&](uint i) { wave_walk(t, i); }); break;
    case 5: wave_next(t); break;
    case 6: each(32 * groups(A_GROW), how, [&](uint i) { wave_grow(t, c, in_piece(level, i)); }); break;
    case 7: each(groups(A_LISTS), how, [&](uint g) { wave_lists(t, c, *aim, piece_of(level, g)); }); break;
    case 8: each(32 * groups(A_SHOW), how, [&](uint i) { wave_show(t, i); }); break;
    case 9: each(32 * groups(A_LEAF), how, [&](uint i) {
            i = in_piece(level, i);
            wave_leaf(t, c, i);
            for (uint x = 0; x < 2; x++) wave_read(t, c, 2 * i + x, at->idx, at->val, at->cnt);
        }); break;
    case 14: each(32 * groups(A_BACK), how, [&](uint i) { wave_back(t, out, in_piece(level, i)); }); break;
    case 15: each(32 * groups(A_UP), how, [&](uint i) { wave_up(t, i); }); break;
    }
}
// Steps that may run at the same time, `steps` of them: what each is, its wave among `asks`, its level. They do with several threads
// (`how`), and come in either order with one.
struct StepAt { uint what, wave, level; };
void gs_wave_stage(const Tables* w, const WaveAt* at, const WAsk* asks, const GAims* aim, const StepAt* s, uint steps, const float* out, const float* y, uint* how) {
    if (how[1] < 2 || steps < 2) {
        bool turned = how[0] != 0 && (how[0] >> 7 & 1) != 0;
        for (uint k = 0; k < steps; k++) {
            const StepAt& e = s[turned ? steps - 1 - k : k];
            step_of(w, at, asks[e.wave], aim, e.what, e.level, out, y, how);
        }
        return;
    }
    std::vector<Worker> all;
    for (uint k = 0; k < steps; k++) all.emplace_back([=] {
        uint own[2] = {how[0] == 0 ? 0 : how[0] + k, how[1]};
        step_of(w, at, asks[s[k].wave], aim, s[k].what, s[k].level, out, y, own);
    });
    for (auto& a : all) a.join();
    if (how[0] != 0) how[0] = how[0] * 1664525u + 1013904223u;
}
}
