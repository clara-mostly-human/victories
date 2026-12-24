// ---- (test copy) one step at a time, and what the graphics chip made of the same memory held against it
#include <map>
#include <tuple>
#include <array>
extern "C" {
// 0 the queue, 1 lines alone, 2 lists, 3 new positions and their boards, 4 the way back; 5: the boards once more
void gs_one(const Tables* w, const WaveAt* at, const WAsk* a, const GAims* aim, int step, const float* out) {
    Wave t = wave_at(at, a); World c = world(w); WCount& N = *t.N;
    switch (step) {
    case 0: wave_split(t, 0, 0); break;
    case 1: for (uint i = 0; i < 32 * N.args[A_WALK][0]; i++) wave_walk(t, i); break;
    case 2: for (uint i = 0; i < N.args[A_LISTS][0]; i++) wave_lists(t, c, *aim, i); break;
    case 3: for (uint i = 0; i < 32 * N.args[A_LEAF][0]; i++) { wave_leaf(t, c, i); for (uint x = 0; x < 2; x++) wave_read(t, c, 2 * i + x, at->idx, at->val, at->cnt); } break;
    case 4: for (uint i = 0; i < 32 * N.args[A_BACK][0]; i++) wave_back(t, out, i); break;
    case 5: for (uint i = 0; i < 64 * N.args[A_LEAF][0]; i++) wave_read(t, c, i, at->idx, at->val, at->cnt); break;
    }
}
uint gs_groups(const WCount* N, int step) { const int at[5] = {0, A_WALK, A_LISTS, A_LEAF, A_BACK}; return step == 0 ? 0 : N->args[at[step]][0]; }
static bool near_(float a, float b, float by) { return a == b || fabsf(a - b) <= by * (1.0f + fabsf(a)) || (a != a && b != b); }
// items compared, and how many of them are not the same; `far`: the largest difference of a number that may differ in its last bits
struct Same { uint items, other; float far; uint what[8]; };
void gs_same(int step, const WaveAt* A, const WaveAt* B, const WAsk* ask, Same* s) {
    Wave a = wave_at(A, ask), b = wave_at(B, ask); WCount &N = *a.N, &M = *b.N;
    auto no = [&](int k) { s->other++; s->what[k]++; };
    auto fl = [&](float x, float y) { float d = fabsf(x - y); if (d > s->far) s->far = d; };
    if (step == 0) {
        // the wave's head; then what every pair of turns of every position got, in whatever order it lies: a position is one item's at most
        if (N.now != M.now || N.begun != M.begun || N.wide != M.wide || N.rows != M.rows || N.waves != M.waves || N.full != M.full || a.fresh->now != b.fresh->now) no(0);
        typedef std::map<std::tuple<uint, uint, uint>, std::array<uint, 7>> Sent;
        auto all = [&](const Wave& t) { Sent m;
            for (uint i = 0; i < t.N->items; i++) { WItem& I = t.items[i]; m[{I.up == NONE ? NONE : t.items[I.up].node, I.x, I.y}] = {I.q, I.node, I.at[0], I.at[1], I.way, 9, t.sums[i].left}; }
            for (uint i = 0; i < t.N->lines_now; i++) { WLine& L = t.lines[i]; m[{t.items[L.item].node, L.x, L.y}] = {L.many, L.node, L.at[0], L.at[1], L.pair, L.state, 0}; }
            return m; };
        Sent p = all(a), q = all(b);
        for (auto& e : p) { s->items++; auto f = q.find(e.first); if (f == q.end()) no(1); else if (f->second != e.second) no(f->second[0] != e.second[0] ? 2 : 3); }
        for (auto& e : q) if (!p.count(e.first)) no(4);
        if (N.capped != M.capped || N.met != M.met) no(5);
        if (N.items != M.items || N.lines_now != M.lines_now || N.args[A_WALK][0] != M.args[A_WALK][0]) no(6);
        if (M.busy != 0 || M.head != M.tail) no(7);
    }
    if (step == 1) {
        for (uint i = 0; i < N.lines_now; i++) {
            WLine &x = a.lines[i], &y = b.lines[i]; s->items++;
            if (x.state != y.state) { no(0); continue; }
            if (x.node != y.node || x.len != y.len) { no(1); continue; }
            if (x.state == L_NEW && x.pair != y.pair) { no(2); continue; }
            if ((x.leaf != 0) != (y.leaf != 0) || (y.leaf != 0 && b.leaf[y.leaf - 1] != i)) { no(3); continue; }
            if (x.state == L_VALUE) fl(x.v, y.v);
            if (memcmp(a.tails + i * TAIL, b.tails + i * TAIL, x.len * sizeof(WStep))) no(4);
        }
        if (N.leaves != M.leaves || N.growing != M.growing || N.stopped != M.stopped || N.steps != M.steps) no(5);
        for (int k : {A_LISTS, A_LEAF}) if (N.args[k][0] != M.args[k][0]) no(6);
    }
    if (step == 2) for (uint i = 0; i < N.growing; i++) {
        uint n = a.lines[a.grow[i]].node; s->items++; WNode &x = a.nodes[n], &y = b.nodes[n];
        if (!x.grown || !y.grown) { no(0); continue; }
        if (memcmp(&a.pos[x.grown - 1], &b.pos[y.grown - 1], sizeof(GPos))) { no(1); continue; }
        if (x.len != y.len) { no(2); continue; }
        for (uint f = 0; f < 2; f++) for (uint k = 0; k < (x.len >> 16 * f & 0xffff); k++) {
            const GAct &p = a.acts[x.at[f] * ACT_STEP + k], &q = b.acts[y.at[f] * ACT_STEP + k];
            fl(p.prior, q.prior);
            if (p.code != q.code) { if (near_(p.prior, q.prior, 1e-5f)) { s->what[7]++; } else no(3); }
            else if (!near_(p.prior, q.prior, 1e-4f)) no(4);
        }
    }
    if (step == 3) {
        for (uint i = 0; i < N.leaves; i++) {
            s->items++; WLine &x = a.lines[a.leaf[i]], &y = b.lines[b.leaf[i]]; WNode &p = a.nodes[x.id], &q = b.nodes[y.id];
            if (memcmp(&a.leaf_pos[i], &b.leaf_pos[i], sizeof(GPos))) { no(0); continue; }
            if (x.v != y.v || p.v != q.v || p.state != q.state || p.parent != q.parent || p.pair != q.pair || q.n || q.w != 0.0f || q.len) no(1);
            if (x.state != L_AGAIN) { WKid &e = b.kids[q.place]; if (e.id != y.id + 1 || (e.from & ((1u << NODE_BITS_) - 1)) != q.parent || (e.at[0] >> 24) != q.pair >> 16 || (e.at[1] >> 24) != (q.pair & 0xffff)) no(2); }
        }
        for (uint v = 0; v < 2 * N.leaves; v++) {
            if (a.nodes[a.lines[a.leaf[v >> 1]].id].state != W_READY) continue;
            s->items++;
            if (A->cnt[v] != B->cnt[v]) { no(3); continue; }
            if (memcmp(A->idx + v * CAPIN, B->idx + v * CAPIN, A->cnt[v] * 2)) { no(4); continue; }
            bool ok = true;
            for (uint k = 0; k < A->cnt[v]; k++) { float x = A->val[v * CAPIN + k], y = B->val[v * CAPIN + k]; fl(x, y); ok = ok && near_(x, y, 1e-6f); }
            if (!ok) no(5);
            if (a.seen[v].a != b.seen[v].a || a.seen[v].b != b.seen[v].b) no(6);
        }
        if (N.nodes != M.nodes || a.fresh->n != b.fresh->n || a.fresh->had != b.fresh->had) no(7);
    }
    if (step == 4) {
        for (uint r = 0; r < a.fresh->n; r++) {
            s->items++; uint at = ((N.rows + r) & (a.C->ring - 1)) * OUT;
            for (uint k = 0; k < OUT; k++) if (a.rows[at + k] != b.rows[at + k]) { no(0); break; }
            WBoard& e = b.boards[b.seen[b.seen[r].view].a & b.C->known_mask];
            if (e.now != M.now || e.row - M.rows >= b.fresh->n || b.seen[b.seen[e.row - M.rows].view].a != e.a || b.seen[b.seen[e.row - M.rows].view].b != e.b) no(1);
        }
        for (uint i = 0; i < N.nodes; i++) { s->items++; if (a.nodes[i].n != b.nodes[i].n) no(2); fl(a.nodes[i].w, b.nodes[i].w); fl(a.nodes[i].v, b.nodes[i].v); if (a.nodes[i].at[0] != b.nodes[i].at[0]) no(3); }
        for (uint i = 0; i < N.acts * ACT_STEP; i++) { if (a.acts[i].n != b.acts[i].n) no(4); if (a.acts[i].n) fl(a.acts[i].w, b.acts[i].w); }
        for (uint i = 0; i < N.items; i++) if (a.sums[i].n != b.sums[i].n || a.sums[i].left != 0 || b.sums[i].left != 0) no(5);
        if (N.lines != M.lines) no(6);
    }
}
}
