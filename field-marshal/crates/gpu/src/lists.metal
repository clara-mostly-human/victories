#ifdef WAVE
// ---------------------------------------------------------------- what the CPU used to do for each new position of a wave
//
// `wave_lists`: which list of turns each side has there, by all that the list depends on (`list_key` in grow3.rs, bit by bit the same).
// One that is not there yet the CPU makes when the waves it has asked for are done: until then the position waits (`nt` 0). It is asked for
// when the position is to be worked on (`wave_want`): two in three never are.
// `wave_hint`: what a solve with a tick less came to there is where it begins. `wave_keep` writes that down when a solve is done.
struct WvList {
    ulong key;             // (with the world on top)
    uint at;
    ushort nt, few;        // (nt 0: free)
};
struct WvLack {            // a position that waits for a list, or both
    uint node, r;
    uint side, none;       // which (bit 0 ours, 1 theirs)
    ulong key[2];
};
#define HTURNS 24
struct WvHint {            // of one with two ticks to go or more; the turns as its picture shows them, from where the one is who does them
    uint key[4];
    float est;
    ushort n[2];
    uint turn[2][HTURNS];
};
struct WvHintLast {
    uint key[4];
    float est;
    uint none;
};
constant uint HLAST = 0x80000000;

inline int wv_strays(thread const Ctx& c, int i, int k) {
    thread const GFighter& f = c.s.f[i];
    thread const GFighter& o = c.s.f[1 - i];
    const int steps = f.cd_move > k ? 0 : 1 + (k - imax_(f.cd_move, 0)) / imax_(c.R->move_cooldown, 1);
    const int dash = f.cd_dash < k ? c.R->dash_distance : 0;
    const bool near = k > 0 || cheb(f.px, f.py, o.px, o.py) <= 2 + (o.cd_dash <= 0 ? c.R->dash_distance : 1);
    int push = 0;
    for (int a = 0; a < c.R->n_attacks; a++) {
        if (c.R->atk_kind[a] != K_BURST) continue;
        push = o.cd_attack[a] <= k && near ? c.R->atk_push[a] : 0;
        break;
    }
    return steps + dash + push;
}
inline ulong wv_list_key(thread const Ctx& c, uint world, int seat, int r) {
    thread const GFighter& f = c.s.f[seat];
    thread const GFighter& o = c.s.f[1 - seat];
    ulong k = (ulong)world << 57;
    uint at = 0;
    #define LPUT(v, bits) { k |= (ulong)(uint)(v) << at; at += bits; }
    const bool acts = f.state == IDLE && f.alive && o.alive;
    LPUT(acts ? 1 : 0, 1)
    if (!acts) return k;
    const int apart = cheb(f.px, f.py, o.px, o.py);
    bool gun = false, ice = false, burst = false;
    for (int a = 0; a < c.R->n_attacks; a++) {
        if (f.cd_attack[a] != 0) continue;
        const int kind = c.R->atk_kind[a];
        if (kind == K_PROJ) {
            const int own = f.cd_dash == 0 ? c.R->dash_distance : f.cd_move == 0 ? 1 : 0;
            gun = gun || apart <= own + c.R->atk_speed[a] * r + wv_strays(c, 1 - seat, r - 1) + 1;
        } else if (kind == K_AREA) {
            ice = ice || r > c.R->move_cooldown + 1;
        } else {
            burst = true;
        }
    }
    LPUT(gun ? 1 : 0, 1)
    LPUT(ice ? 1 : 0, 1)
    LPUT(burst ? 1 : 0, 1)
    LPUT(f.cd_move == 0 ? 1 : 0, 1)
    LPUT(f.cd_dash == 0 ? 1 : 0, 1)
    LPUT(0, 1)
    LPUT(f.px, 6)
    LPUT(f.py, 6)
    const int held = o.state == IDLE ? 0 : imax_(o.state_end - c.s.tick + 1, 1);
    if (!gun && !ice) {
        const bool near = apart <= (burst ? 2 * c.R->dash_distance + 1 : 1);
        LPUT(near ? 1 : 0, 1)
        if (near) {
            LPUT(o.px, 6)
            LPUT(o.py, 6)
        }
        return k;
    }
    LPUT(o.px, 6)
    LPUT(o.py, 6)
    LPUT(r, 5)
    LPUT(iclamp(imax_(o.cd_move, held), 0, r), 5)
    LPUT(iclamp(imax_(o.cd_dash, held), 0, r), 5)
    for (int a = 0; a < c.R->n_attacks; a++) {
        if (c.R->atk_kind[a] != K_BURST) continue;
        LPUT(iclamp(f.cd_attack[a], 0, r), 5)
        LPUT(iclamp(imax_(o.cd_attack[a], held), 0, r), 5)
    }
    const int heals = pads_near(c, 1 - seat, r, 0);
    const bool sooner = pads_near(c, seat, r, 1) == 0 && (heals == 0 || o.hp + heals * (c.R->has_health ? c.R->health_amount : 0) <= c.R->max_hp) && (pads_near(c, seat, r, 0) == 0 || o.hp > harm(c, seat, r));
    LPUT(sooner ? 1 : 0, 1)
    return k;
}
inline void wv_lists(thread Ctx& c, uint n, uint d, device const WvState& s, device WvNode& q, device const WvList* lists, device WvLack* lack, device WvHead& h, bool want) {
    wv_load(c, s);
    WvLack w{n, d, 0, 0, {0, 0}};
    for (int z = 0; z < 2; z++) {
        const ulong key = wv_list_key(c, s.world, z == 0 ? s.x : 1 - s.x, (int)d);
        w.key[z] = key;
        q.nt[z] = 0;
        w.side |= 1u << z;
        for (uint at = wv_slot(key);; at++) {
            device const WvList& l = lists[at & h.lists_mask];
            if (l.nt == 0) break;
            if (l.key != key) continue;
            q.list[z] = l.at;
            q.nt[z] = l.nt;
            q.few[z] = l.few;
            w.side &= ~(1u << z);
            break;
        }
    }
    q.spare[1] = w.side != 0 && !want ? 1 : 0;
    if (w.side == 0 || !want) return;
    const uint i = atomic_fetch_add_explicit(&h.n_lack, 1, memory_order_relaxed);
    if (i < h.lack_max) lack[i] = w;
    else atomic_fetch_or_explicit(&h.full, 4096, memory_order_relaxed);
}
kernel void wave_lists(WV_WORLD, device const WvState* states [[buffer(4)]], device WvNode* nodes [[buffer(6)]], device const WvMiss* misses [[buffer(14)]], device const uint* born [[buffer(15)]],
                       device const WvList* lists [[buffer(10)]], device WvLack* lack [[buffer(11)]], uint tid [[thread_position_in_grid]]) {
    if (tid >= wv_n(h.l[r].born, h.mmax)) return;
    const uint n = misses[born[tid]].node;
    WV_CTX(c, W, states[n].world)
    wv_lists(c, n, r - 1, states[n], nodes[n], lists, lack, h, h.eager != 0);
}
// (the same for the first positions)
kernel void wave_first(WV_WORLD, device const WvState* states [[buffer(4)]], device WvNode* nodes [[buffer(6)]], device const WvList* lists [[buffer(10)]], device WvLack* lack [[buffer(11)]],
                       uint tid [[thread_position_in_grid]]) {
    WV_CTX(c, W, states[tid].world)
    wv_lists(c, tid, h.depth, states[tid], nodes[tid], lists, lack, h, true);
}

// ---- turns as a picture shows them
inline uint wv_dir(int2 v) {
    for (uint d = 0; d < 8; d++) if (DXS[d] == v.x && DYS[d] == v.y) return d;
    return 0;
}
inline uint wv_shown(uint t, int pic, int2 me, bool back) {
    uint b = t & 31;
    const uint k = (t >> 5) & 7;
    if (b != 0) {
        const uint d = (b - 1) & 7;
        const int2 v = back ? turned_back(pic, DXS[d], DYS[d]) : turned(pic, DXS[d], DYS[d]);
        b = (b >= 9 ? 9 : 1) + wv_dir(v);
    }
    if (k != 1 && k != 3) return (t & ~31u) | b;
    const int2 at = int2((int)((t >> 8) & 255), (int)((t >> 16) & 255));
    int2 v = back ? at - 128 : at - 64 - me;
    v = back ? turned_back(pic, v.x, v.y) + me + 64 : turned(pic, v.x, v.y) + 128;
    v = clamp(v, 0, 255);
    return b | k << 5 | (uint)v.x << 8 | (uint)v.y << 16;
}
inline void wv_hint(thread Ctx& c, thread const Win& W, uint id, int d, device const WvState& s, device WvHead& h, device WvNode& q, device const float2* bounds, device WvAsk* asks, device float2* ests,
                    device const uint* turns, device const WvHint* hints, device const WvHintLast* lasts, device const uint* table, bool first) {
    // (what it seemed to be is told once, the turns when it has its lists)
    const bool there = q.nt[0] != 0 && q.nt[1] != 0;
    if (h.hints_mask == 0 || q.made != 0 || (!first && !there)) return;
    WLook l;
    wv_load(c, s);
    look(c, W, h.rosy == 7 ? d : d - 1, l);      // (7: from a solve of as many ticks, to see what the best of guesses would do)
    int pic;
    const Hsh k = win_key(c, W, s.x, l, pic);
    if (c.flags != 0) return;
    const uint4 key = uint4((uint)k.a, (uint)(k.a >> 32), (uint)k.b, (uint)(k.b >> 32));
    uint at = wv_slot(k.a), v;
    float est;
    while (true) {
        v = table[at++ & h.hints_mask];
        if (v == 0) return;
        const bool last = (v & HLAST) != 0;
        v = (v & ~HLAST) - 1;
        if (last) {
            if (any(uint4(lasts[v].key[0], lasts[v].key[1], lasts[v].key[2], lasts[v].key[3]) != key)) continue;
            est = lasts[v].est;
            v = NONE;
        } else {
            if (any(uint4(hints[v].key[0], hints[v].key[1], hints[v].key[2], hints[v].key[3]) != key)) continue;
            est = hints[v].est;
        }
        break;
    }
    if (first) {
        atomic_fetch_add_explicit(&h.hinted, 1, memory_order_relaxed);
        est = clamp(est, bounds[id].x, bounds[id].y);
        if (h.only == 0 || id >= h.roots) asks[id].aim = est;   // (else it is what is asked about it)
        ests[id] = float2(est);
        device WvNode* nodes = &q - id;
        if (q.base != NONE) nodes[q.base].news = h.turn;
        if (q.kin != NONE) nodes[q.kin].kin_news = h.turn;
    }
    if (v == NONE || !there) return;
    device const WvHint& o = hints[v];
    if (o.n[0] == 0 || o.n[1] == 0) return;
    ushort on[2][HTURNS];
    uint n[2] = {0, 0};
    for (int z = 0; z < 2; z++) {
        const int i = z == 0 ? s.x : 1 - s.x;
        const int2 me = int2(c.s.f[i].px, c.s.f[i].py);
        device const uint* list = turns + q.list[z];
        for (uint t = 0; t < o.n[z]; t++) {
            const uint want = wv_shown(o.turn[z][t], pic, me, true);
            const int2 aim = int2((int)((want >> 8) & 255), (int)((want >> 16) & 255));
            uint is = NONE;
            float off = 1e9f;
            for (uint j = 0; j < q.nt[z]; j++) {
                const uint u = list[j];
                if (((u ^ want) & 127) != 0) continue;
                // (the shot whose line is nearest)
                const float2 a = float2(aim - 64 - me), b = float2(int2((int)((u >> 8) & 255), (int)((u >> 16) & 255)) - 64 - me);
                const float far = u == want ? -1 : ((u >> 5) & 7) != ((want >> 5) & 7) ? 1e8f : length(normalize(a + 1e-3f) - normalize(b + 1e-3f)) + 1e-4f * length(a - b);
                if (far < off) {
                    off = far;
                    is = j;
                }
            }
            if (is == NONE) continue;
            // (in order, each once)
            uint p = 0;
            while (p < n[z] && on[z][p] < is) p++;
            if (p < n[z] && on[z][p] == is) continue;
            for (uint j = n[z]; j > p; j--) on[z][j] = on[z][j - 1];
            on[z][p] = (ushort)is;
            n[z]++;
        }
    }
    if (n[0] == 0 || n[1] == 0 || !wv_new_guess(h, q, id)) return;
    for (int z = 0; z < 2; z++) {
        for (uint i = 0; i < WG; i++) {
            if (i < n[z]) wv_g(q).on[z][i] = on[z][i];
            wv_g(q).used[z][i] = 0;
            wv_g(q).mix[z][i] = 0;
            wv_g(q).strip[z][i] = NONE;
        }
        q.n[z] = (ushort)n[z];
        q.fresh[z] = (1u << n[z]) - 1;
        q.nx[z] = q.xcap[z] = q.ccap[z] = q.xdone[z] = 0;
        q.full[z] = 0;
    }
    q.hope[0] = 1000;
    q.hope[1] = -1000;
    q.firm[0] = q.firm[1] = 0;
    q.now = 0;
    q.made = 1;
}
kernel void wave_hint(WV_WORLD, device const WvState* states [[buffer(4)]], device WvNode* nodes [[buffer(6)]], device const float2* bounds [[buffer(7)]], device WvAsk* asks [[buffer(8)]],
                      device const uint* table [[buffer(10)]], device const WvHint* hints [[buffer(11)]], device const WvHintLast* lasts [[buffer(12)]], device const uint* turns [[buffer(13)]],
                      device const WvMiss* misses [[buffer(14)]], device const uint* born [[buffer(15)]], device float2* ests [[buffer(18)]], uint tid [[thread_position_in_grid]]) {
    if (tid >= wv_n(h.l[r].born, h.mmax)) return;
    const uint n = misses[born[tid]].node;
    WV_CTX(c, W, states[n].world)
    wv_hint(c, W, n, (int)r - 1, states[n], h, nodes[n], bounds, asks, ests, turns, hints, lasts, table, true);
}
// (those that had to wait for a list, and the first positions)
kernel void wave_late(WV_WORLD, device const WvState* states [[buffer(4)]], device WvNode* nodes [[buffer(6)]], device const float2* bounds [[buffer(7)]], device WvAsk* asks [[buffer(8)]],
                      device const uint* table [[buffer(10)]], device const WvHint* hints [[buffer(11)]], device const WvHintLast* lasts [[buffer(12)]], device const uint* turns [[buffer(13)]],
                      device const WvLack* lack [[buffer(14)]], device float2* ests [[buffer(18)]], uint tid [[thread_position_in_grid]]) {
    const uint n = lack[tid].node;
    WV_CTX(c, W, states[n].world)
    wv_hint(c, W, n, (int)lack[tid].r, states[n], h, nodes[n], bounds, asks, ests, turns, hints, lasts, table, n < h.roots);
}
// Of those asked for (after `wave_veil`): which are to be worked on and have no lists yet. They may be there by now, or are asked for.
kernel void wave_want(WV_WORLD, device const WvState* states [[buffer(4)]], device WvNode* nodes [[buffer(6)]], device const float2* bounds [[buffer(7)]], device WvAsk* asks [[buffer(8)]],
                      device const uint* table [[buffer(10)]], device const WvHint* hints [[buffer(11)]], device const WvHintLast* lasts [[buffer(12)]], device const uint* turns [[buffer(13)]],
                      device const WvList* lists [[buffer(14)]], device WvLack* lack [[buffer(15)]], device const uint* asked [[buffer(16)]], device float2* ests [[buffer(18)]], uint tid [[thread_position_in_grid]]) {
    if (tid >= wv_n(h.l[r].asked, h.lmax)) return;
    const uint id = asked[r * h.lmax + tid];
    device WvNode& q = nodes[id];
    if (q.spare[1] == 0 || (q.base != NONE && q.opened == 0)) return;
    // (as `wave_begin`)
    const int ia = atomic_load_explicit(&asks[id].a, memory_order_relaxed), ib = atomic_load_explicit(&asks[id].b, memory_order_relaxed);
    const float a = ia == INT_MAX ? q.a : ia / 65536.0f, b = ia == INT_MAX ? q.b : ib / 65536.0f, eps = wv_eps(h, r);
    const float2 v = bounds[id];
    if (v.y - v.x <= eps || v.x >= b - eps || v.y <= a + eps) return;
    WV_CTX(c, W, states[id].world)
    wv_lists(c, id, r, states[id], q, lists, lack, h, true);
    wv_hint(c, W, id, (int)r, states[id], h, q, bounds, asks, ests, turns, hints, lasts, table, false);
}

// ---- when a solve is done: what the next one, with a tick more, begins with
inline void wv_keep_put(device atomic_uint* table, uint mask, ulong key, uint v) {
    for (uint at = wv_slot(key);;) {
        uint was = 0;
        if (atomic_compare_exchange_weak_explicit(&table[at & mask], &was, v, memory_order_relaxed, memory_order_relaxed)) return;
        if (was != 0) at++;
    }
}
kernel void wave_keep(device const WvState* states [[buffer(4)]], device const WvNode* nodes [[buffer(6)]], device const WvAsk* asks [[buffer(8)]], device const ulong2* keys [[buffer(9)]],
                      device atomic_uint* table [[buffer(10)]], device WvHint* hints [[buffer(11)]], device const uint* turns [[buffer(13)]], device const float2* ests [[buffer(18)]],
                      device WvHead& h [[buffer(26)]], uint tid [[thread_position_in_grid]]) {
    device const WvNode& q = nodes[tid];
    if (q.made == 0) return;
    const uint i = atomic_fetch_add_explicit(&h.hints_n, 1, memory_order_relaxed);
    device WvHint& to = hints[i];
    device const WvState& s = states[tid];
    const ulong2 k = keys[tid];
    to.key[0] = (uint)k.x;
    to.key[1] = (uint)(k.x >> 32);
    to.key[2] = (uint)k.y;
    to.key[3] = (uint)(k.y >> 32);
    const float2 e = ests[tid];
    to.est = !untried(e.x) && !untried(e.y) ? (e.x + e.y) * 0.5f : !untried(e.x) ? e.x : !untried(e.y) ? e.y : asks[tid].aim;
    for (int z = 0; z < 2; z++) {
        const int j = z == 0 ? s.x : 1 - s.x;
        const int2 me = int2(s.f[j].px, s.f[j].py);
        uint last = 0, n = 0;
        for (uint t = 0; t < q.n[z]; t++) last = max(last, (uint)wv_g(q).used[z][t]);
        for (uint t = 0; t < q.n[z] && n < HTURNS; t++) {
            if (wv_g(q).used[z][t] == last) to.turn[z][n++] = wv_shown(turns[q.list[z] + wv_g(q).on[z][t]], s.pic, me, false);
        }
        to.n[z] = (ushort)n;
    }
    wv_keep_put(table, h.hints_mask, k.x, i + 1);
}
kernel void wave_keep_last(device const float2* bounds [[buffer(7)]], device const ulong2* keys [[buffer(9)]], device atomic_uint* table [[buffer(10)]], device WvHintLast* hints [[buffer(12)]],
                           device WvHead& h [[buffer(26)]], uint tid [[thread_position_in_grid]]) {
    const uint n = h.nmax - 1 - tid;
    const ulong2 k = keys[n];
    hints[tid] = WvHintLast{{(uint)k.x, (uint)(k.x >> 32), (uint)k.y, (uint)(k.y >> 32)}, 0.5f * (bounds[n].x + bounds[n].y), 0};
    wv_keep_put(table, h.hints_mask, k.x, (tid + 1) | HLAST);
}

// ---- what a layer came to, added up over the waves (and whether all of its cells were played: there is one part)
kernel void wave_sum(constant uint& r [[buffer(25)]], device WvHead& h [[buffer(26)]], uint gid [[thread_position_in_grid]]) {
    if (gid != 0) return;
    device WvLayer& l = h.l[r];
    const uint act = wv_n(l.act, h.lmax), cells = atomic_load_explicit(&l.cells.n, memory_order_relaxed);
    h.sum[r][0] += act;
    h.sum[r][1] += cells;
    h.sum[r - 1][2] += atomic_load_explicit(&l.born.n, memory_order_relaxed);
    if (r == h.depth && atomic_load_explicit(&l.asked.n, memory_order_relaxed) != 0) h.waves += 1;
    if (cells != 0) h.played = h.wave;
    if (h.now_n < cells) atomic_fetch_or_explicit(&h.full, 1024, memory_order_relaxed);
}
#endif
