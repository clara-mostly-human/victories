// The kernels' functions on the processor, one item after another: what the graphics chip should give, on any machine.
#ifdef __APPLE__
typedef unsigned long ulong;  // (macOS has uint and ushort but not this one)
#endif
// (all of the library's headers before gs.h, which gives `thread` and `constant` a meaning of their own)
#include <algorithm>
#include <array>
#include <chrono>
#include <cmath>
#include <cstddef>
#include <cstdint>
#include <cstring>
#include <tuple>
#include <utility>
#include <vector>
#ifdef __ARM_NEON
#include <arm_neon.h>
#endif
#include "gs.h"
#define OUT 72
#include "tree.h"
#include "flow.h"
extern "C" {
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
static_assert(offsetof(GPos, s) == 4 * W_SHOTS && offsetof(GPos, a) == 4 * W_AREAS && sizeof(GPos) % 4 == 0, "a position's words");
static World world(const Tables* t) { return World{t->R, t->walls, t->free, t->los, t->near7, t->sweeps, t->dirs, t->reach, t->bounce, t->sums != 0}; }
unsigned gs_sizes(int k) {
    const unsigned z[10] = {sizeof(GPos), sizeof(GF), sizeof(GShot), sizeof(GArea), sizeof(GRules), sizeof(GAims), sizeof(GAct), sizeof(GNode), sizeof(FlowKid), sizeof(FlowHow)};
    return z[k];
}
void gs_step(const Tables* t, const GPos* in, const uint* codes, GPos* out, int n) {
    World c = world(t);
    for (int i = 0; i < n; i++) step(c, in[i], out[i], codes[2 * i], codes[2 * i + 1]);
}
void gs_encode(const Tables* t, const GPos* in, ushort* idx, float* val, ushort* cnt, int n) {
    World c = world(t);
    for (int v = 0; v < 2 * n; v++) {
        Out o = inputs_at(idx + (size_t)v * CAPIN, val + (size_t)v * CAPIN, false);
        cnt[v] = (ushort)encode(c, in[v / 2], v & 1, o);
    }
}
// `out`: 72 numbers a view, the score first; lists of `TURNS_MAX` a view
void gs_lists(const Tables* t, const GPos* in, const GAims* aim, const float* out, float even, uint* codes, float* priors, ushort* cnt, int n) {
    World c = world(t);
    for (int v = 0; v < 2 * n; v++) {
        const GPos& s = in[v / 2];
        uint code[TURNS_MAX];
        float prior[TURNS_MAX];
        int k = turns(c, s, v & 1, *aim, code);
        shares(out + (size_t)v * 72 + 1, even, k, code, prior);
        for (int i = 0; i < k; i++) {
            codes[(size_t)v * TURNS_MAX + i] = code[i];
            priors[(size_t)v * TURNS_MAX + i] = prior[i];
        }
        cnt[v] = (ushort)k;
    }
}

// the steady flow (`flow.h`)
Flow* gs_flow(const FlowHow* how, GNode* nodes, GPos* pos, GAct* acts, FlowKid* table, uint places) {
    Flow* f = new Flow();
    f->H = *how;
    f->nodes = nodes; f->pos = pos; f->acts = acts; f->table = table; f->buckets = places / BUCKET;
    f->lines.resize(how->most + 256 + 64 + how->walkers);
    f->round = 0;
    f->joins = how->join;
    f->goal = ~0u;
    f->part = PART_LEN(how->max_acts);
    f->left = f->least = 0.0f;
    f->weigh = 0;
    f->weigh_every = 256;
    f->coarse = 1024.0f;
    f->chance = 1;
    f->direct = false;
    f->start = 0;
    f->in_row = 0;
    return f;
}
void gs_flow_close(Flow* f) { delete f; }
// sums of results from `from` on are rounded by chance (`flow_add`), as it begins from 1024
void gs_flow_coarse(Flow* f, float from) { f->coarse = from; }
// positions with `from` lines and more are weighed from now on (`flow_weigh`); 0: none
void gs_flow_weigh(Flow* f, unsigned from) {
    if (from != 0 && f->weigh == 0) f->weighed.assign(f->H.max_nodes, 0);
    f->weigh = from;
}
void gs_flow_weigh_every(Flow* f, unsigned lines) { f->weigh_every = lines; }
void gs_flow_weigh_now(Flow* f, unsigned node) { flow_weigh(*f, node); }
// a new tree: the first position is in `pos[0]`, its answer is the first thing asked for
void gs_flow_plant(Flow* f) {
    f->H.join = f->joins;
    flow_forget(*f);
    f->first = -1;
    f->cuts.clear();
    f->root = 0;
    for (uint p = 0; p < ALL_PARTS; p++) f->tops[p] = flow_part(*f, p);
    f->n_nodes = f->waiting = f->tired = f->walking = f->settled = 0;
    f->walk.clear();
    f->room.clear(); f->ghosts.clear(); f->asks.clear(); f->kids.clear();
    for (uint i = 0; i < f->lines.size(); i++) f->room.push_back(i);
    f->told = FlowTold{};
    f->apart = false;
    f->abroad.clear();
    flow_new(*f, NONE, 0);
}
// one half of a search (`FlowAbroad`): from now on, with the root shared
void gs_flow_apart(Flow* f, float core, float grain, uint most) {
    f->most_lent = most;
    f->grain = grain;
    f->apart = true;
    f->core = core;
    f->little = 0.0f;
    f->owned = f->lent = 0;
    f->took.clear();
    f->shared.clear();
    flow_share(*f, 0, f->root);
}
// position `node` is shared from now on, as the `k`th. To be said again whenever its counts are changed from outside
void gs_flow_share(Flow* f, unsigned k, unsigned node) { flow_share(*f, k, node); }
// what `pair` leads to from position `node`, NONE: nothing yet; with `add` it is asked for then, if there is room
unsigned gs_flow_kid(Flow* f, unsigned node, unsigned pair, bool add) {
    FlowKid* k = flow_kid(*f, node, pair, false);
    if (!add || flow_full(*f)) return k != NULL ? k->id - 1 : NONE;
    return k == NULL ? flow_new(*f, node, pair) : f->nodes[k->id - 1].place == NONE ? flow_wake(*f, node, pair, k->id - 1) : k->id - 1;
}
// what comes after `node`: the pairs of turns and where they lead, at most `most`. `i` and `j` are the turns that lines took there. Most positions have all of it
// in one place of the table, which is far quicker than asking for one pair after another
unsigned gs_flow_under(const Flow* f, unsigned node, const unsigned* i, unsigned m, const unsigned* j, unsigned l, unsigned (*out)[2], unsigned most) {
    const FlowKid* b = flow_home(*f, node);
    uint n = 0;
    for (uint k = 0; k < BUCKET && n < most && !flow_free(*f, b[k]); k++)
        if ((b[k].from & ((1u << NODE_BITS) - 1)) == node) {
            out[n][0] = (b[k].acts[0] >> 24) << 16 | b[k].acts[1] >> 24;
            out[n++][1] = b[k].id - 1;
        }
    if (flow_free(*f, b[BUCKET - 1])) return n;
    for (uint x = 0; x < m; x++)
        for (uint y = 0; y < l; y++) read_soon(f->table + (size_t)(key_of(node, i[x] << 16 | j[y]) & (f->buckets - 1)) * BUCKET);
    for (uint x = 0; x < m; x++)
        for (uint y = 0; y < l && n < most; y++) {
            const FlowKid* k = flow_next(*f, node, i[x] << 16 | j[y]);
            if (k == NULL || (k >= b && k < b + BUCKET)) continue;
            out[n][0] = i[x] << 16 | j[y];
            out[n++][1] = k->id - 1;
        }
    return n;
}
// position `node`, its lists and the place of what comes after it are read next
void gs_flow_soon(const Flow* f, unsigned node) {
    const GNode& d = f->nodes[node];
    for (uint x = 0; x < 2; x++) fetch_line(f->acts + d.acts[x]);
    fetch_line(flow_home(*f, node));
    fetch_line(f->pos + node);
}
void gs_soon(const void* p) { fetch(p); }
// what comes after `node` is forgotten: the pair that leads there leads nowhere until somebody asks for it anew. (Its lines under way end where they are)
void gs_flow_cut(Flow* f, unsigned node) {
    GNode& d = f->nodes[node];
    FlowKid& k = f->table[d.spare];
    if (d.parent == NONE || k.id != node + 1) return;
    // (the place stays taken: others lie behind it)
    k.from = ((1u << NODE_BITS) - 1) | f->round << NODE_BITS;
    d.parent = NONE;
    d.same = 0;
}
// (`flow_put`)
unsigned gs_flow_put(Flow* f, unsigned from, unsigned pair, const GPos* pos, float v, unsigned n, float w, unsigned len, const GAct* a, const GAct* b, unsigned link) { return flow_put(*f, from, pair, *pos, v, n, w, len, a, b, link); }
// where the other half's tree lies from now on (`FlowThere`)
void gs_flow_there(Flow* f, const WNode* nodes, const GPos* pos, const GAct* acts, const WKid* kids, unsigned round, unsigned mask) {
    f->there = {nodes, pos, acts, kids, round, mask};
    if (f->links.empty()) f->links.assign(f->H.max_nodes, 0);
}
// the place in the other half's tree that position `node` came over from, + 1, 0: none; and another one
unsigned gs_flow_link(const Flow* f, unsigned node) { return f->links.empty() ? 0 : f->links[node]; }
void gs_flow_relink(Flow* f, unsigned node, unsigned link) { if (!f->links.empty()) f->links[node] = link; }
bool gs_flow_known(Flow* f, unsigned from, unsigned pair, float v, unsigned result) { return flow_known(*f, from, pair, v, result); }
bool gs_flow_passes(const Flow* f, unsigned node) { return flow_passes(*f, node); }
unsigned gs_flow_busy(const Flow* f, unsigned* out, unsigned most) { return flow_busy(*f, out, most); }
// for how many lines that were for the other half, position by position: where they ended, the pair they picked. Returns how many there are
unsigned gs_flow_abroad(const Flow* f, unsigned* node, unsigned* pair, unsigned* many, unsigned most) {
    uint n = 0;
    for (const FlowAbroad& l : f->abroad)
        if (l.pair != NONE) {
            if (n < most) {
                node[n] = l.step.at;
                pair[n] = l.pair;
                many[n] = l.many;
            }
            n++;
        }
    return n;
}
void gs_flow_recall(Flow* f, uint most) { flow_recall(*f, most); }
// how many lines the other half may have had at a pair that this one takes by itself; the positions it took since the last call
unsigned gs_flow_took(Flow* f, float core, float little, unsigned* out, unsigned most) {
    f->core = core;
    f->little = little;
    uint n = std::min((uint)f->took.size(), most);
    for (uint i = 0; i < n; i++) std::tie(out[2 * i], out[2 * i + 1]) = f->took[f->took.size() - 1 - i];
    f->took.resize(f->took.size() - n);
    return n;
}
unsigned gs_flow_far(const Flow* f) { return (uint)f->abroad.size(); }
unsigned gs_flow_lent(const Flow* f) { return f->lent; }
// lines until `lines` have gone down or there is nothing to do before the next answers; returns how many went down
int gs_flow_walk(Flow* f, int lines) { return flow_walk(*f, lines); }
// the lines on their way go to their end, no new ones start
void gs_flow_finish(Flow* f) {
    uint most = f->H.most;
    f->H.most = 0;
    while (!f->walk.empty()) flow_walk(*f, 1);
    f->H.most = most;
}
// no more than `lines` lines, counted from the planting
void gs_flow_goal(Flow* f, unsigned lines) { f->goal = lines; }
// lines waiting at once, no more than the flow was made for
void gs_flow_most(Flow* f, unsigned lines) { f->H.most = lines; }
// how the ways to a position share it (`FlowHow::join`), from the next planting on
void gs_flow_join(Flow* f, unsigned join) { f->joins = join; }
// pairs of turns worked out ahead, a position that a line waited for
void gs_flow_pull(Flow* f, float c) { f->H.c = c; }
void gs_flow_kids(Flow* f, unsigned kids) { f->H.kids = kids; }
void gs_flow_together(Flow* f, unsigned many, unsigned heavy) { f->H.together = many; f->H.heavy = heavy; }
// how many lines are still to come for each that went through the root, and how many of them a position must expect for what
// comes after it to be worked out ahead (0: all of them are)
void gs_flow_left(Flow* f, float left, float least) { f->left = left; f->least = least; }
// no line that was stopped is counted any more
void gs_flow_unstop(Flow* f) { flow_unstop(*f); }
// this half's lines begin at these positions from now on, so many at each: (position, lines, the first of the pairs of turns that lead there, how many), and the pairs:
// (position, pair). NULL: at the root again
void gs_flow_starts(Flow* f, const unsigned* at, unsigned n, const unsigned* ways, unsigned many) {
    f->direct = at != NULL;
    // (those under way keep their number: it only says whose room they took)
    f->starts.clear();
    for (uint i = 0; i < n; i++) f->starts.push_back({at[4 * i], at[4 * i + 1], at[4 * i + 2], at[4 * i + 3], 0, 0});
    f->before.clear();
    for (uint i = 0; i < many; i++) f->before.push_back({ways[2 * i], ways[2 * i + 1]});
    f->start = 0;
    f->in_row = 0;
}
// how many lines are still to begin (at the root there is no end)
unsigned gs_flow_to_come(const Flow* f) { uint n = f->direct ? 0 : ~0u >> 1; for (const FlowStart& s : f->starts) n += s.want - std::min(s.want, s.got); return n; }
// the root
unsigned gs_flow_at(const Flow* f) { return f->root; }
// the position a pair of the root's turns leads to, when its answer is there and the game goes on from it; NONE otherwise
unsigned gs_flow_child(const Flow* f, unsigned i, unsigned j) {
    FlowKid* k = flow_kid(*f, f->root, i << 16 | j, false);
    if (k == NULL || f->nodes[k->id - 1].q == N_AWAY || f->nodes[k->id - 1].result != 0) return NONE;
    return k->id - 1;
}
void gs_flow_root(Flow* f, unsigned id) { flow_root(*f, id); }
// (see `flow_keep`) `ends`: where the lists of each part end now, when it was done
int gs_flow_keep(Flow* f, int x, unsigned turn, unsigned most, double seconds, unsigned* ends) {
    int r = flow_keep(*f, x, turn, most, seconds);
    if (r != KEEP_DONE) return r;
    // (every position has another number now)
    std::fill(f->weighed.begin(), f->weighed.end(), 0);
    for (uint p = 0; p < PARTS; p++) ends[p] = f->tops[p];
    return KEEP_DONE;
}
// lines from now on begin with turn `turn` of fighter `x`, the other's turns in the shares they have at the root now; x < 0: no longer
void gs_flow_first(Flow* f, int x, unsigned turn) {
    f->first = x;
    if (x < 0) return;
    const GNode& d = f->nodes[f->root];
    f->first_turn = turn;
    f->started = 0;
    uint len = d.len >> (16 * (1 - x)) & 0xffff;
    f->odds.assign(len, 0.0);
    f->given.assign(len, 0);
    for (uint i = 0; i < len; i++) f->odds[i] = (double)f->acts[d.acts[1 - x] + i].n / (double)(d.n > 0 ? d.n : 1);
}
// positions in the store, and the room their lists take, going by the fullest part
void gs_flow_room(const Flow* f, unsigned* nodes, unsigned* acts) {
    uint most = 0;
    for (uint p = 0; p < PARTS; p++) most = std::max(most, f->tops[p] - p * f->part);
    *nodes = f->n_nodes;
    *acts = PARTS * most;
}
unsigned gs_flow_batch(Flow* f, GAsk* out, unsigned most) { return flow_batch(*f, out, most); }
bool gs_flow_full(const Flow* f) { return flow_full(*f); }
unsigned gs_flow_wants(const Flow* f) { return (uint)(f->asks.size() + f->kids.size()); }
void gs_flow_settle(Flow* f, const GAsk* asks, const GGot* got, unsigned n, unsigned what) { flow_settle(*f, asks, got, n, what); }
void gs_flow_told(const Flow* f, FlowTold* out, unsigned* nodes, unsigned* waiting) { *out = f->told; *nodes = f->n_nodes; *waiting = f->waiting; }
// the graphics chip's part, one position after another: turns played and inputs, then (the network's numbers in `out`) the lists
void gs_flow_step(const Tables* w, GPos* pos, const GAsk* asks, GGot* got, unsigned n, ushort* idx, float* val, ushort* cnt) {
    World c = world(w);
    for (uint i = 0; i < n; i++) {
        if (asks[i].from != NONE) step(c, pos[asks[i].from], pos[asks[i].id], asks[i].code[0], asks[i].code[1]);
        const GPos& s = pos[asks[i].id];
        got[i].name = name_of(s);
        got[i].result = (uint)s.result | (s.flags != 0 ? 256u : 0u);
        for (uint f = 0; f < 2; f++) {
            Out o = inputs_at(idx + (2 * i + f) * CAPIN, val + (2 * i + f) * CAPIN, false);
            cnt[2 * i + f] = (ushort)encode(c, s, (int)f, o);
        }
    }
}
void gs_flow_learn(const Tables* w, const GPos* pos, const GAims* aim, const GAsk* asks, GGot* got, unsigned n, const float* out, float even, GAct* acts, unsigned* n_acts) {
    World c = world(w);
    for (uint v = 0; v < 2 * n; v++) {
        const GPos& s = pos[asks[v / 2].id];
        uint code[TURNS_MAX];
        float prior[TURNS_MAX];
        uint k = (uint)turns(c, s, (int)(v & 1), *aim, code);
        shares(out + (size_t)v * OUT + 1, even, (int)k, code, prior);
        uint at = *n_acts;
        *n_acts += (k + LIST_STEP - 1) / LIST_STEP * LIST_STEP;
        for (uint i = 0; i < k; i++) new_act(acts[at + i], code[i], prior[i]);
        got[v / 2].acts[v & 1] = at;
        got[v / 2].len[v & 1] = k;
        if (v & 1) got[v / 2].v = tanh((out[(size_t)(v - 1) * OUT] - out[(size_t)v * OUT]) * 0.5f);
    }
}

// The same for many cores, the network's part on the Neural Engine (cores.rs): several threads have a piece of one batch each.

// What the network said of a board, found by its inputs' name. Threads write here while others read, so a sum over it all goes with it:
// a board that is half one and half another does not count.
struct CoresKept {
    uint a, b, sum, there;
    _Float16 out[OUT];
};
static uint kept_sum(const CoresKept& k) {
    ulong h = (ulong)k.a << 32 | k.b, w[OUT / 4];
    memcpy(w, k.out, sizeof w);
    for (ulong x : w) h = (h ^ x) * 0x9e3779b97f4a7c15ull, h ^= h >> 29;
    return (uint)(h >> 32);
}
// A batch, as all of its threads see it.
struct CoresJob {
    const Tables* w;
    const GAims* aim;
    const GAsk* asks;
    GGot* got;
    GPos* pos;
    GAct* acts;
    uint* n_acts;           // where the next list goes, which ends before `acts_end`
    uint* rows;             // boards that the network has to read
    int* row;               // of each view: where it stands among these, -1: it is in `said`
    GName* name;
    _Float16* said;
    _Float16* x;            // the network's inputs, `x_row` numbers from one board to the next, and what it says of them
    const _Float16* y;
    size_t x_row, y_row;
    CoresKept* kept;        // none, or `mask` + 1 of them
    uint mask, salt, n_in, acts_end;
    float even;
};
enum { CORES_PIECE = 32 };
// Positions `from` to `to` of the batch: the turns played, and the inputs of the boards the network has not seen.
void gs_cores_make(const CoresJob* j, unsigned from, unsigned to) {
    World c = world(j->w);
    ushort idx[2 * CORES_PIECE][CAPIN];
    float val[2 * CORES_PIECE][CAPIN];
    int many[2 * CORES_PIECE];
    for (uint i = from; i < to; i++) {
        const GAsk& a = j->asks[i];
        if (a.from != NONE) step(c, j->pos[a.from], j->pos[a.id], a.code[0], a.code[1]);
        const GPos& s = j->pos[a.id];
        j->got[i].name = GName{0, 0};
        j->got[i].result = (uint)s.result | (s.flags != 0 ? 256u : 0u);
        for (uint f = 0; f < 2; f++) {
            uint at = 2 * (i - from) + f;
            Out o = inputs_at(idx[at], val[at], j->kept != nullptr);
            o.name.a += j->salt;
            many[at] = encode(c, s, (int)f, o);
            j->name[2 * i + f] = o.name;
            if (j->kept) {
                const char* k = (const char*)&j->kept[o.name.a & j->mask];
                __builtin_prefetch(k), __builtin_prefetch(k + sizeof(CoresKept) - 1);
            }
        }
    }
    for (uint v = 2 * from; v < 2 * to; v++) {
        const GName k = j->name[v];
        if (j->kept) {
            CoresKept e;
            memcpy(&e, &j->kept[k.a & j->mask], sizeof e);
            if (e.there != 0 && e.a == k.a && e.b == k.b && e.sum == kept_sum(e)) {
                j->row[v] = -1;
                memcpy(j->said + (size_t)v * OUT, e.out, sizeof e.out);
                continue;
            }
        }
        uint row = __atomic_fetch_add(j->rows, 1, __ATOMIC_RELAXED), at = v - 2 * from;
        j->row[v] = (int)row;
        _Float16* x = j->x + row * j->x_row;
        memset(x, 0, j->n_in * sizeof *x);
        for (int i = 0; i < many[at]; i++) x[idx[at][i]] = (_Float16)val[at][i];
    }
}
static const _Float16* said_of(const CoresJob* j, uint v) { return j->row[v] < 0 ? j->said + (size_t)v * OUT : j->y + (size_t)j->row[v] * j->y_row; }
// What the first `n` positions are worth, once the network has read its boards.
void gs_cores_values(const CoresJob* j, unsigned n) {
    for (uint i = 0; i < n; i++) j->got[i].v = tanh(((float)said_of(j, 2 * i)[0] - (float)said_of(j, 2 * i + 1)[0]) * 0.5f);
}
// The lists of turns of positions `from` to `to`, after that.
void gs_cores_lists(const CoresJob* j, unsigned from, unsigned to) {
    World c = world(j->w);
    for (uint v = 2 * from; v < 2 * to; v++) {
        const _Float16* said = said_of(j, v);
        uint code[TURNS_MAX];
        float out[OUT], prior[TURNS_MAX];
        for (uint i = 0; i < OUT; i++) out[i] = (float)said[i];
        uint k = (uint)turns(c, j->pos[j->asks[v / 2].id], (int)(v & 1), *j->aim, code);
        shares(out + 1, j->even, (int)k, code, prior);
        uint at = __atomic_fetch_add(j->n_acts, (k + LIST_STEP - 1) / LIST_STEP * LIST_STEP, __ATOMIC_RELAXED);
        if (at + TURNS_MAX <= j->acts_end) for (uint i = 0; i < k; i++) new_act(j->acts[at + i], code[i], prior[i]);
        j->got[v / 2].acts[v & 1] = at;
        j->got[v / 2].len[v & 1] = k;
        if (j->kept && j->row[v] >= 0) {
            CoresKept e;
            e.a = j->name[v].a, e.b = j->name[v].b, e.there = 1;
            memcpy(e.out, said, sizeof e.out);
            e.sum = kept_sum(e);
            memcpy(&j->kept[e.a & j->mask], &e, sizeof e);
        }
    }
}
}
