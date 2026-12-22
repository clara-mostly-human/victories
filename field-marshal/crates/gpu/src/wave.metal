#ifdef WAVE
// ---------------------------------------------------------------- whole games, all at once
//
// Every position met is kept once, with a floor and a ceiling of its worth and a guess of the few
// turns each side needs there. In one wave all that is asked for goes down through the ticks (each
// guessed turn against every turn of the other side, the positions that are new) and all answers come
// back up: a floor is what one side's guess holds against every turn of the other, a ceiling likewise.
// Nothing waits for anything within a wave, and what is known is true at any time.

#define WG 24   // turns in a guess
#define WP TP
// (NONE: a cell's worth is all in its gain; duo.metal has it)
constant uint BAD = 0xFFFFFFFE, WAITS = 0xFFFFFFFD;
constant float FULL = 30000;

struct WvF {
    short hp, state_end, outside, power;
    char px, py, state, alive;
    uchar step, dash, cd[4];
};
struct WvP {
    short dx, dy;
    char ox, oy, px, py;
    uchar k, bounces, owner, attack;
};
struct WvA {
    short launched, explodes;
    char px, py, ox, oy;
    uchar owner, attack;
};
struct WvState {
    short tick, zone;
    uchar n_proj, n_areas, world, x;
    uchar pads, over;
    WvF f[2];
    WvP p[WP];
    WvA a[GA];
    short respawn[NPADS];
};
static_assert(sizeof(WvF) == 18 && sizeof(WvP) == 12 && sizeof(WvA) == 10, "WvF");
static_assert(sizeof(WvState) == 102 + 12 * WP, "WvState");

struct WvNode {
    float a, b;            // what is asked in this wave: only worths between the two matter
    uint strip[2][WG];     // where each guessed turn's cells begin, one for every turn of the other
    uint list[2];          // where each side's turns begin in the lists, and how many there are
    ushort nt[2];
    ushort n[2];           // turns in the guess, ours and theirs
    uint fresh[2];         // those whose cells are not there yet
    ushort on[2][WG];      // which turns
    uchar used[2][WG];     // and the last wave each was in the mix
    uint made;             // 1: there is a guess; 2 and 4: our floor, their ceiling is worked on in this wave
};
static_assert(sizeof(WvNode) == 8 + 8 * WG + 24 + 4 * WG + 2 * WG + 4, "WvNode");
struct WvAsk {
    atomic_int a, b;       // times 65536
    atomic_uint wave;
    uint pad;
};
struct WvStrip {
    uint node, turn;       // bit 31: it is theirs
};
struct WvCell {
    uint child;            // (until it is played, and while its position is being made: the strip)
    short gain;
    ushort turn;           // the other side's
};
struct WvMiss {
    ulong k[2];
    uint cell, rep, node, slot;
};
struct WvCount {
    atomic_uint n, groups, one, two;
};
struct WvLayer {
    WvCount asked, act, cells, miss, born;
    uint from, part, all_miss, all_born;    // where its cells begin, parts of them done, and what those came to
    uint each[3], act_from;                 // a group for each position worked on, and where those begin
};
struct WvHead {
    WvLayer l[17];
    atomic_uint nodes, lasts, strips, bad, full;
    uint wave;
    // room: positions, slots of the table less one, positions asked for in a layer, cells,
    // strips, cells played at once (each can lead to a new position)
    // (nmid: from there on they are last ticks, numbered from the end)
    uint nmax, mask, lmax, cmax, smax, mmax, nmid;
    uint roots, depth;
    float eps;
    // how often no solution of a small game was found in the steps there are, and the steps in all
    atomic_uint slow, steps, games;
    // the part of a layer's cells that is played: from where, how many, and the groups for it
    uint now_from, now_n;
    uint now_groups[3];
    uint tries;             // turns put into a guess at once beside those the mixes ask for
};

inline uint wv_add(device WvCount& c, uint k) {
    uint i = atomic_fetch_add_explicit(&c.n, k, memory_order_relaxed);
    uint g = (i + k + 31) / 32 - (i + 31) / 32;
    if (g != 0) atomic_fetch_add_explicit(&c.groups, g, memory_order_relaxed);
    return i;
}
inline uint wv_n(device WvCount& c, uint most) { return min(atomic_load_explicit(&c.n, memory_order_relaxed), most); }

#define WV_WORLD constant GRules* worlds [[buffer(0)]], device const uchar* walls [[buffer(1)]], \
    device const uchar* blocked [[buffer(2)]], device const uchar* los [[buffer(3)]], device const GSweep* sweeps [[buffer(5)]], \
    constant GWin* wins [[buffer(21)]], device const ulong* around [[buffer(22)]], device const uchar* reach [[buffer(23)]], \
    device const uchar* legs [[buffer(24)]], constant uint& r [[buffer(25)]], device WvHead& h [[buffer(26)]]
#define WV_CTX(c, W, which) \
    CTX(c) \
    c.R = &worlds[which]; \
    c.walls = walls; \
    c.blocked = blocked; \
    c.los = los; \
    c.sweeps = sweeps; \
    Win W; \
    W.w = &wins[which]; \
    W.around = around; \
    W.reach = reach; \
    W.legs = legs; \
    c.win = &W;

inline void wv_load(thread Ctx& c, device const WvState& s) {
    c.s.seed = 0;
    c.s.rng = 0;
    c.s.tick = s.tick;
    c.s.zone_radius = s.zone;
    c.s.n_proj = s.n_proj;
    c.s.n_areas = s.n_areas;
    c.s.next_id = 1;
    c.s.res_set = s.over;
    for (int i = 0; i < 2; i++) {
        device const WvF& a = s.f[i];
        thread GFighter& f = c.s.f[i];
        f.px = a.px;
        f.py = a.py;
        f.hp = a.hp;
        f.state = a.state;
        f.state_end = a.state_end;
        f.cd_move = a.step;
        f.cd_dash = a.dash;
        f.cd_shout = 0;
        for (int k = 0; k < NATK; k++) f.cd_attack[k] = a.cd[k];
        f.ticks_outside = a.outside;
        f.invulnerable = 0;
        f.alive = a.alive;
        f.damage_dealt = 0;
        f.power_until = a.power == -32768 ? NO_BUFF : (int)a.power;
    }
    int leg = c.win->w->speed * (int)SUB;
    for (int j = 0; j < s.n_proj; j++) {
        device const WvP& a = s.p[j];
        thread GProj& p = c.s.p[j];
        p.id = 0;
        p.owner = a.owner;
        p.attack = a.attack;
        p.ox = a.ox;
        p.oy = a.oy;
        p.tx = a.ox + a.dx;
        p.ty = a.oy + a.dy;
        p.traveled = a.k * leg;
        p.max_travel = UNLIMITED;
        p.px = a.px;
        p.py = a.py;
        p.ex = 0;
        p.ey = 0;
        p.speed = c.R->atk_speed[a.attack];
        p.damage = c.R->atk_damage[a.attack];
        p.bounces_left = a.bounces;
    }
    for (int j = 0; j < s.n_areas; j++) {
        device const WvA& a = s.a[j];
        thread GArea& b = c.s.a[j];
        b.id = 0;
        b.owner = a.owner;
        b.attack = a.attack;
        b.px = a.px;
        b.py = a.py;
        b.ox = a.ox;
        b.oy = a.oy;
        b.launched = a.launched;
        b.explodes = a.explodes;
        b.radius = c.R->atk_radius[a.attack];
        b.damage = c.R->atk_damage[a.attack];
        b.slow = c.R->atk_slow[a.attack];
    }
    for (int k = 0; k < NPADS; k++) {
        c.s.pad_avail[k] = (s.pads >> k) & 1;
        c.s.pad_respawn[k] = s.respawn[k];
    }
    c.n_in = s.n_proj;
    c.n_ways = 0;
    c.air = 0;
    c.hp_lost[0] = 0;
    c.hp_lost[1] = 0;
    c.slam[0] = 0;
    c.slam[1] = 0;
    c.flags = 0;
    c.who = -1;
}
inline void wv_save(thread Ctx& c, device WvState& s, uint world, uint x) {
    s.tick = c.s.tick;
    s.zone = c.s.zone_radius;
    s.n_proj = c.s.n_proj;
    s.n_areas = c.s.n_areas;
    s.world = world;
    s.x = x;
    s.over = c.s.res_set;
    int leg = c.win->w->speed * (int)SUB;
    for (int i = 0; i < 2; i++) {
        thread const GFighter& f = c.s.f[i];
        device WvF& a = s.f[i];
        a.px = f.px;
        a.py = f.py;
        a.hp = f.hp;
        a.state = f.state;
        a.state_end = f.state_end;
        a.step = f.cd_move;
        a.dash = f.cd_dash;
        for (int k = 0; k < NATK; k++) a.cd[k] = f.cd_attack[k];
        a.outside = f.ticks_outside;
        a.alive = f.alive;
        a.power = f.power_until == NO_BUFF ? -32768 : (short)f.power_until;
    }
    for (int j = 0; j < c.s.n_proj; j++) {
        thread const GProj& p = c.s.p[j];
        device WvP& a = s.p[j];
        a.dx = p.tx - p.ox;
        a.dy = p.ty - p.oy;
        a.ox = p.ox;
        a.oy = p.oy;
        a.px = p.px;
        a.py = p.py;
        a.k = p.traveled / imax_(leg, 1);
        a.bounces = p.bounces_left;
        a.owner = p.owner;
        a.attack = p.attack;
    }
    for (int j = 0; j < c.s.n_areas; j++) {
        thread const GArea& b = c.s.a[j];
        device WvA& a = s.a[j];
        a.launched = b.launched;
        a.explodes = b.explodes;
        a.px = b.px;
        a.py = b.py;
        a.ox = b.ox;
        a.oy = b.oy;
        a.owner = b.owner;
        a.attack = b.attack;
    }
    uint pads = 0;
    for (int k = 0; k < NPADS; k++) {
        pads |= (uint)(c.s.pad_avail[k] != 0) << k;
        s.respawn[k] = c.s.pad_respawn[k];
    }
    s.pads = pads;
}

// A turn as the lists have it: body (0 none, 1-8 a step, 9-16 a dash), what is done (0 nothing, 1 a shot, 2 the repulsor,
// 3 frost, 4 the gun is used but no shot is in the air: what all its shots have in common) and the tile aimed at, plus 64.
inline Turn wv_turn(thread const Win& W, uint t) {
    int b = (int)(t & 31), k = (int)((t >> 5) & 7);
    Turn u;
    u.mv = b >= 1 && b <= 8 ? b - 1 : -1;
    u.dash = b >= 9 ? b - 9 : -1;
    u.akind = k == 0 || k == 4 ? 0 : 4;
    u.aid = k == 1 ? W.w->gun_at : k == 2 ? W.w->burst_at : k == 3 ? W.w->frost_at : 0;
    u.tx = (int)((t >> 8) & 255) - 64;
    u.ty = (int)((t >> 16) & 255) - 64;
    return u;
}
// Plays the two turns, ours and theirs; false: the port cannot.
inline bool wv_tick(thread Ctx& c, thread const Win& W, device const WvState& s, uint ours, uint theirs, thread int& gain) {
    wv_load(c, s);
    int x = s.x, before = lead(c, x);
    Turn u[2];
    u[x] = wv_turn(W, ours);
    u[1 - x] = wv_turn(W, theirs);
    step(c, u[0], u[1], 0);
    for (int i = 0; i < 2; i++) {
        if ((((i == x ? ours : theirs) >> 5) & 7) == 4) c.s.f[i].cd_attack[W.w->gun_at] = imax_(c.R->atk_cooldown[W.w->gun_at] - 1, 0);
    }
    gain = lead(c, x) - before;
    return c.flags == 0;
}
// (of a cell: the turns, by the strip and its own)
inline uint2 wv_pair(device const WvNode& q, device const uint* turns, uint turn, uint t) {
    bool theirs = (turn >> 31) != 0;
    uint mine = turn & 0x7FFFFFFF;
    return theirs ? uint2(turns[q.list[0] + t], turns[q.list[1] + mine]) : uint2(turns[q.list[0] + mine], turns[q.list[1] + t]);
}
inline uint wv_slot(ulong a) { return (uint)((a * 0x9E3779B97F4A7C15UL) >> 32); }

// ---- a new wave: what is not known well enough yet of the positions it is all about
kernel void wave_reset(device WvHead& h [[buffer(26)]], device const float2* bounds [[buffer(7)]], device WvAsk* asks [[buffer(8)]],
                       device uint* asked [[buffer(16)]], uint gid [[thread_position_in_grid]]) {
    if (gid != 0) return;
    h.wave += 1;
    const uint end = h.l[1].from;       // (the cells of the waves before)
    for (int k = 0; k < 17; k++) {
        h.l[k].part = h.l[k].all_miss = h.l[k].all_born = 0;
        device WvCount* c = &h.l[k].asked;
        for (int i = 0; i < 5; i++) {
            atomic_store_explicit(&c[i].n, 0, memory_order_relaxed);
            atomic_store_explicit(&c[i].groups, 0, memory_order_relaxed);
            atomic_store_explicit(&c[i].one, 1, memory_order_relaxed);
            atomic_store_explicit(&c[i].two, 1, memory_order_relaxed);
        }
    }
    if (atomic_load_explicit(&h.full, memory_order_relaxed) != 0) return;
    uint n = 0;
    for (uint i = 0; i < h.roots; i++) {
        if (bounds[i].y - bounds[i].x <= h.eps * h.depth) continue;
        atomic_store_explicit(&asks[i].a, (int)(-FULL * 65536), memory_order_relaxed);
        atomic_store_explicit(&asks[i].b, (int)(FULL * 65536), memory_order_relaxed);
        asked[h.depth * h.lmax + n++] = i;
    }
    if (n > 0) wv_add(h.l[h.depth].asked, n);
    h.l[h.depth].from = end;
    h.l[h.depth].act_from = 0;
}

// ---- the next part of a layer's cells, and what it takes; the first time also where the next layer's begin
kernel void wave_part(constant uint& r [[buffer(25)]], device WvHead& h [[buffer(26)]], uint gid [[thread_position_in_grid]]) {
    if (gid != 0) return;
    device WvLayer& l = h.l[r];
    uint n = min(atomic_load_explicit(&l.cells.n, memory_order_relaxed), h.cmax - l.from), done = min(l.part * h.mmax, n);
    if (l.part == 0) {
        h.l[r - 1].from = l.from + n;
        l.each[0] = wv_n(l.act, h.lmax);
        l.each[1] = l.each[2] = 1;
        h.l[r - 1].act_from = l.act_from + l.each[0];
        if (l.act_from + l.each[0] > h.lmax) {
            atomic_fetch_or_explicit(&h.full, 32, memory_order_relaxed);
            l.each[0] = 0;
        }
    }
    if (atomic_load_explicit(&h.full, memory_order_relaxed) != 0) done = n;
    h.now_from = l.from + done;
    h.now_n = min(n - done, h.mmax);
    h.now_groups[0] = (h.now_n + 31) / 32;
    h.now_groups[1] = h.now_groups[2] = 1;
    l.part += 1;
    l.all_miss += atomic_load_explicit(&l.miss.n, memory_order_relaxed);
    l.all_born += atomic_load_explicit(&l.born.n, memory_order_relaxed);
    atomic_store_explicit(&l.miss.n, 0, memory_order_relaxed);
    atomic_store_explicit(&l.miss.groups, 0, memory_order_relaxed);
    atomic_store_explicit(&l.born.n, 0, memory_order_relaxed);
    atomic_store_explicit(&l.born.groups, 0, memory_order_relaxed);
}

// ---- layer r: which of those asked for need work, and the cells that are missing there
kernel void wave_begin(constant uint& r [[buffer(25)]], device WvHead& h [[buffer(26)]], device WvNode* nodes [[buffer(6)]],
                       device const float2* bounds [[buffer(7)]], device WvAsk* asks [[buffer(8)]], device WvStrip* strips [[buffer(11)]],
                       device WvCell* cells [[buffer(12)]], device const uint* asked [[buffer(16)]], device uint* act [[buffer(17)]],
                       device const float* ests [[buffer(18)]], uint tid [[thread_position_in_grid]]) {
    device WvLayer& l = h.l[r];
    if (tid >= wv_n(l.asked, h.lmax)) return;
    uint id = asked[r * h.lmax + tid];
    float a = atomic_load_explicit(&asks[id].a, memory_order_relaxed) / 65536.0f, b = atomic_load_explicit(&asks[id].b, memory_order_relaxed) / 65536.0f;
    atomic_store_explicit(&asks[id].a, INT_MAX, memory_order_relaxed);
    atomic_store_explicit(&asks[id].b, INT_MIN, memory_order_relaxed);
    float2 v = bounds[id];
    float eps = h.eps * r;
    if (v.y - v.x <= eps || v.x >= b - eps || v.y <= a + eps) return;
    device WvNode& q = nodes[id];
    if (q.made == 0) {
        for (int z = 0; z < 2; z++) {
            q.n[z] = 1;
            q.fresh[z] = 1;
            q.on[z][0] = 0;
            q.used[z][0] = 0;
        }
    }
    // Only what is likely to be so gets proven: that it is worth `b` at least, or `a` at most; both only
    // if it seems to be worth something in between.
    float e = ests[id];
    q.made = 1 | (e > a + eps || e >= b - eps ? 2 : 0) | (e < b - eps || e <= a + eps ? 4 : 0);
    q.a = a;
    q.b = b;
    for (int z = 0; z < 2; z++) {
        if (!((q.made >> (1 + z)) & 1)) continue;
        uint nc = q.nt[1 - z];
        for (uint f = q.fresh[z]; f != 0; f &= f - 1) {
            int i = (int)ctz(f);
            uint s = atomic_fetch_add_explicit(&h.strips, 1, memory_order_relaxed);
            uint at = l.from + wv_add(l.cells, nc);
            if (s >= h.smax || at + nc > h.cmax) {
                atomic_fetch_or_explicit(&h.full, s >= h.smax ? 1 : 2, memory_order_relaxed);
                return;
            }
            q.strip[z][i] = at;
            strips[s] = WvStrip{id, (uint)q.on[z][i] | (uint)z << 31};
            for (uint k = 0; k < nc; k++) cells[at + k] = WvCell{s, 0, (ushort)k};
        }
        q.fresh[z] = 0;
    }
    uint at = l.act_from + wv_add(l.act, 1);
    if (at < h.lmax) act[at] = id;
}

// ---- the cells: a tick is played, and the position it leads to looked up
kernel void wave_play(WV_WORLD, device const WvState* states [[buffer(4)]], device const ulong2* keys [[buffer(9)]],
                      device const uint* table [[buffer(10)]], device const WvStrip* strips [[buffer(11)]], device WvCell* cells [[buffer(12)]],
                      device const uint* turns [[buffer(13)]], device const WvNode* nodes [[buffer(6)]], device WvMiss* misses [[buffer(14)]],
                      uint tid [[thread_position_in_grid]]) {
    device WvLayer& l = h.l[r];
    if (tid >= h.now_n) return;
    uint cell = h.now_from + tid;
    WvCell o = cells[cell];
    const uint strip = o.child;
    WvStrip of = strips[strip];
    device const WvState& s = states[of.node];
    uint world = s.world, x = s.x;
    WV_CTX(c, W, world)
    int gain;
    uint2 two = wv_pair(nodes[of.node], turns, of.turn, o.turn);
    o.child = NONE;
    bool fine = wv_tick(c, W, s, two.x, two.y, gain);
    o.gain = (short)gain;
    if (fine && !c.s.res_set) {
        int d = (int)r - 1;
        WLook k;
        look(c, W, d, k);
        int even = 0;
        uint rest[2];
        if (settled(c, W, x, k, even, rest)) {
            o.gain = (short)(gain + even);
        } else if (c.flags == 0) {
            Hsh key = win_key(c, W, x, k);
            if (c.flags == 0 && !c.quiet) {
                uint at = wv_slot(key.a);
                o.child = WAITS;
                while (true) {
                    uint v = table[at & h.mask];
                    if (v == 0) break;
                    if (keys[v - 1].x == key.a && keys[v - 1].y == key.b) {
                        o.child = v - 1;
                        break;
                    }
                    at++;
                }
                if (o.child == WAITS) {
                    uint m = wv_add(l.miss, 1);
                    misses[m] = WvMiss{{key.a, key.b}, cell, m, 0, 0};
                    o.child = strip;
                }
            }
        }
    }
    if (c.flags != 0) {
        atomic_fetch_add_explicit(&h.bad, 1, memory_order_relaxed);
        o = WvCell{BAD, 0, o.turn};
    }
    cells[cell] = o;
}

// ---- the new positions, each once
kernel void wave_same(constant uint& r [[buffer(25)]], device WvHead& h [[buffer(26)]], device const ulong2* keys [[buffer(9)]],
                      device atomic_uint* table [[buffer(10)]], device WvMiss* misses [[buffer(14)]], device uint* born [[buffer(15)]],
                      uint tid [[thread_position_in_grid]]) {
    device WvLayer& l = h.l[r];
    if (tid >= wv_n(l.miss, h.mmax)) return;
    device WvMiss& m = misses[tid];
    ulong a = m.k[0], b = m.k[1];
    uint at = wv_slot(a);
    while (true) {
        device atomic_uint& s = table[at & h.mask];
        uint v = atomic_load_explicit(&s, memory_order_relaxed);
        if (v == 0) {
            if (atomic_compare_exchange_weak_explicit(&s, &v, tid | 0x80000000, memory_order_relaxed, memory_order_relaxed)) {
                uint n = atomic_fetch_add_explicit(r > 2 ? &h.nodes : &h.lasts, 1, memory_order_relaxed);
                if (n >= (r > 2 ? h.nmid : h.nmax - h.nmid)) {
                    atomic_fetch_or_explicit(&h.full, 8, memory_order_relaxed);
                    n = 0;
                }
                if (r <= 2) n = h.nmax - 1 - n;
                m.rep = tid;
                m.node = n;
                m.slot = at & h.mask;
                born[wv_add(l.born, 1)] = tid;
                return;
            }
            if (v == 0) continue;
        }
        if (v >> 31) {
            device const WvMiss& o = misses[v & 0x7FFFFFFF];
            if (o.k[0] == a && o.k[1] == b) {
                m.rep = v & 0x7FFFFFFF;
                return;
            }
        } else if (keys[v - 1].x == a && keys[v - 1].y == b) {
            m.rep = tid;
            m.node = v - 1;
            return;
        }
        at++;
    }
}

kernel void wave_born(WV_WORLD, device WvState* states [[buffer(4)]], device WvNode* nodes [[buffer(6)]],
                      device float2* bounds [[buffer(7)]], device WvAsk* asks [[buffer(8)]], device ulong2* keys [[buffer(9)]],
                      device uint* table [[buffer(10)]], device const WvStrip* strips [[buffer(11)]], device const WvMiss* misses [[buffer(14)]],
                      device const WvCell* cells [[buffer(12)]], device const uint* turns [[buffer(13)]], device float* ests [[buffer(18)]], device const uint* born [[buffer(15)]], uint tid [[thread_position_in_grid]]) {
    device WvLayer& l = h.l[r];
    if (tid >= wv_n(l.born, h.mmax)) return;
    device const WvMiss& m = misses[born[tid]];
    uint n = m.node;
    WvStrip of = strips[cells[m.cell].child];
    uint2 two = wv_pair(nodes[of.node], turns, of.turn, cells[m.cell].turn);
    device const WvState& s = states[of.node];
    uint world = s.world, x = s.x;
    WV_CTX(c, W, world)
    int gain;
    wv_tick(c, W, s, two.x, two.y, gain);
    wv_save(c, states[n], world, x);
    keys[n] = ulong2(m.k[0], m.k[1]);
    float2 v = float2(-1000, 1000);
    if (r > 2) {
        WLook k;
        look(c, W, (int)r - 1, k);
        win_key(c, W, x, k);
        float loss[2], more[2];
        for (int z = 0; z < 2; z++) {
            int hp = c.s.f[z == 0 ? x : 1 - x].hp;
            int most = c.loss[z] + (k.s[0].can_burst || k.s[1].can_burst ? 2 * powered(c, c.R->fighter_collision_damage) : 0);
            loss[z] = most >= hp ? hp + c.R->kill : most;
            more[z] = c.heal[z] * W.w->heal;
        }
        v = float2(-loss[0] - more[1], loss[1] + more[0]);
        nodes[n].made = 0;
        atomic_store_explicit(&asks[n].a, INT_MAX, memory_order_relaxed);
        atomic_store_explicit(&asks[n].b, INT_MIN, memory_order_relaxed);
        atomic_store_explicit(&asks[n].wave, 0, memory_order_relaxed);
    }
    bounds[n] = v;
    ests[n] = clamp(0.0f, v.x, v.y);
    table[m.slot] = n + 1;
}

kernel void wave_link(constant uint& r [[buffer(25)]], device WvHead& h [[buffer(26)]], device WvCell* cells [[buffer(12)]],
                      device const WvMiss* misses [[buffer(14)]], uint tid [[thread_position_in_grid]]) {
    if (tid >= wv_n(h.l[r].miss, h.mmax)) return;
    cells[misses[tid].cell].child = misses[misses[tid].rep].node;
}

inline float2 wv_cell(device const WvCell* cells, device const float2* bounds, uint strip, uint t) {
    WvCell o = cells[strip + t];
    float g = o.gain;
    if (o.child == NONE) return float2(g, g);
    if (o.child >= WAITS) return float2(-1000, 1000);
    return bounds[o.child] + g;
}
// (and what it is likely to be)
inline float wv_est(device const WvCell* cells, device const float2* bounds, device const float* ests, uint at) {
    WvCell o = cells[at];
    float g = o.gain;
    if (o.child == NONE) return g;
    if (o.child >= WAITS) return g;
    return clamp(ests[o.child], bounds[o.child].x, bounds[o.child].y) + g;
}
inline void wv_ask(device WvAsk* asks, device WvHead& h, device uint* asked, device const WvCell* cells, uint r, uint strip, uint t, float a, float b) {
    WvCell o = cells[strip + t];
    if (o.child >= WAITS) return;
    a = clamp(a - o.gain, -FULL, FULL);
    b = clamp(b - o.gain, -FULL, FULL);
    device WvAsk& q = asks[o.child];
    atomic_fetch_min_explicit(&q.a, (int)floor(a * 65536), memory_order_relaxed);
    atomic_fetch_max_explicit(&q.b, (int)ceil(b * 65536), memory_order_relaxed);
    if (atomic_exchange_explicit(&q.wave, h.wave, memory_order_relaxed) == h.wave) return;
    uint i = wv_add(h.l[r - 1].asked, 1);
    if (i < h.lmax) {
        asked[(r - 1) * h.lmax + i] = o.child;
    } else {
        atomic_fetch_or_explicit(&h.full, 16, memory_order_relaxed);
    }
}

// ---- a side's best mix of its guess against every turn of the other
//
// A group for a position. All cells there are of the guess are used: the linear program has a row for each guessed turn and
// a column for each turn of the other side, but only those columns that a mix fails against are put in, a lane each (the
// simplex, column by column; a column comes in with the solution so far). What a mix holds is then taken over all turns.
#define WCOLS 30
struct WvMix {
    float p[WG];        // the mix, all of it 1
    float holds;        // the least it gets
    uint reply[WG];     // the turns of the other side it is held down by, and more that hold it down as much
    int replies;
};
inline float wv_side(device const WvCell* cells, device const float2* bounds, device const float* ests, uint at, float sign) {
    return sign * wv_est(cells, bounds, ests, at);
}
inline void wv_best(thread WvMix& out, thread const uint* strip, int n, uint many, float sign, float tol, device const WvCell* cells, device const float2* bounds,
                    device const float* ests, threadgroup float* shared, uint lane, thread int& steps) {
    // the least of every row alone, and where it is
    float least[WG], low = INFINITY, top = -INFINITY;
    uint where[WG];
    for (int i = 0; i < n; i++) {
        float v = INFINITY, w = -INFINITY;
        uint at = 0;
        for (uint k = lane; k < many; k += 32) {
            float e = wv_side(cells, bounds, ests, strip[i] + k, sign);
            if (e < v) {
                v = e;
                at = k;
            }
            w = max(w, e);
        }
        least[i] = simd_min(v);
        where[i] = simd_min(v == least[i] ? at : 0xFFFFFFFFu);
        low = min(low, least[i]);
        top = max(top, simd_max(w));
    }
    int best = 0;
    for (int i = 1; i < n; i++) best = least[i] > least[best] ? i : best;
    for (int i = 0; i < WG; i++) out.p[i] = 0;
    out.p[best] = 1;
    out.holds = least[best];
    out.reply[0] = where[best];
    out.replies = 1;
    steps = 0;
    if (n == 1 || top - low < 1e-6f) return;
    // (every number of the table 1 to 2)
    const float scale = 1.0f / (top - low);
    // each lane a column: whose (below SLACK a turn of the other side, else a row's own), and its numbers, the goal's last
    constexpr uint SLACK = 0x10000, FREE = 0xFFFFFFFF;
    float c[WG + 1];
    uint who = FREE, row[WG];
    int cols = 0;
    for (int i = 0; i < n; i++) {
        row[i] = SLACK + i;
        bool had = false;
        for (int j = 0; j < i; j++) had = had || where[j] == where[i];
        if (had) continue;
        if ((int)lane == cols) who = where[i];
        cols++;
    }
    if (who != FREE) {
        for (int i = 0; i < n; i++) c[i] = (wv_side(cells, bounds, ests, strip[i] + who, sign) - low) * scale + 1.0f;
        c[n] = -1.0f;
    } else {
        for (int i = 0; i <= n; i++) c[i] = 0;
    }
    // (two for the right side: one nudged so that no two rows give way at once, and the true one)
    if (lane == 30) for (int i = 0; i < n; i++) c[i] = 1.0f + 1e-5f * fract(i * 0.6180340f + 0.1f);
    if (lane == 31) for (int i = 0; i < n; i++) c[i] = 1.0f;
    for (int round = 0; round < 24; round++) {
        for (int go = 0; go < 48; go++) {
            float mine = who != FREE && lane < 30 ? c[n] : 0.0f, m = simd_min(mine);
            if (m >= -1e-6f) break;
            uint b = simd_min(mine == m ? lane : 99u);
            if (lane == b) for (int i = 0; i <= n; i++) shared[i] = c[i];
            simdgroup_barrier(mem_flags::mem_threadgroup);
            int a = -1;
            if (lane == 30) {
                float ratio = INFINITY;
                for (int i = 0; i < n; i++) {
                    if (shared[i] <= 1e-5f) continue;
                    float k = max(c[i], 0.0f) / shared[i];
                    if (k < ratio) {
                        ratio = k;
                        a = i;
                    }
                }
            }
            a = simd_broadcast(a, 30);
            if (a < 0) break;
            steps++;
            const float inv = 1.0f / shared[a];
            uint left = row[a];
            row[a] = simd_broadcast_first(simd_max(lane == b ? who : 0u));
            if (lane == b) {
                who = left;
                for (int i = 0; i <= n; i++) c[i] = -shared[i] * inv;
                c[a] = inv;
            } else {
                const float x = c[a] * inv;
                for (int i = 0; i <= n; i++) c[i] = fma(-shared[i], x, c[i]);
                c[a] = x;
            }
            simdgroup_barrier(mem_flags::mem_threadgroup);
        }
        // the mix: what the goal's row has under the rows' own
        float p[WG], sum = 0;
        for (int i = 0; i < n; i++) {
            float v = simd_max(who == SLACK + (uint)i && lane < 30 ? c[n] : 0.0f);
            p[i] = v > 1e-6f ? v : 0.0f;
            sum += p[i];
        }
        if (!(sum > 0)) return;
        for (int i = 0; i < n; i++) p[i] /= sum;
        float worst = INFINITY;
        uint at = 0;
        for (uint k = lane; k < many; k += 32) {
            float v = 0;
            for (int i = 0; i < n; i++) {
                if (p[i] != 0) v += p[i] * wv_side(cells, bounds, ests, strip[i] + k, sign);
            }
            if (v < worst) {
                worst = v;
                at = k;
            }
        }
        const float w = simd_min(worst);
        const uint add = simd_min(worst == w ? at : 0xFFFFFFFFu);
        if (w >= out.holds) {
            for (int i = 0; i < n; i++) out.p[i] = p[i];
            out.holds = w;
        }
        // (and who holds it down: of the last round, whatever the mix is taken from; with these the other side can hold as much)
        int l = 0;
        for (int i = 0; i < n; i++) {
            float q = simd_broadcast(c[i], 31);
            if (row[i] < SLACK && q > 1e-5f) out.reply[l++] = row[i];
        }
        out.replies = l;
        const float value = low + (1.0f / sum - 1.0f) / scale;
        if (w >= value - tol) return;
        // one more column
        float x[WG];
        for (int i = 0; i < n; i++) x[i] = (wv_side(cells, bounds, ests, strip[i] + add, sign) - low) * scale + 1.0f;
        uint to = cols;
        if (cols < WCOLS) {
            cols++;
        } else {
            // (in place of the one that is farthest from any use)
            float use = who < SLACK && lane < 30 ? c[n] : -1.0f, most = simd_max(use);
            if (most < 0) return;
            to = simd_min(use == most ? lane : 99u);
        }
        float fresh[WG + 1];
        const bool own = who != FREE && who >= SLACK && lane < 30;
        const float f = own ? x[who - SLACK] : 0.0f;
        for (int i = 0; i <= n; i++) {
            fresh[i] = simd_sum(f * c[i]);
            if (i < n && row[i] >= SLACK) fresh[i] += x[row[i] - SLACK];
        }
        fresh[n] -= 1.0f;
        if (lane == to) {
            who = add;
            for (int i = 0; i <= n; i++) c[i] = fresh[i];
        }
    }
}

// Puts a turn into a side's guess, in place of one that was not in the mix for longest if there is no room.
inline void wv_new(device WvNode& q, int z, uint t, thread const float* mix, uint wave) {
    int at = q.n[z];
    for (int i = 0; i < at; i++) {
        if (q.on[z][i] == t) return;
    }
    if (at == WG) {
        int old = 0;
        at = -1;
        for (int i = 0; i < WG; i++) {
            int age = (int)((wave - q.used[z][i]) & 255);
            if (mix[i] == 0 && age > old) {
                old = age;
                at = i;
            }
        }
        if (at < 0) return;
    } else {
        q.n[z] = at + 1;
    }
    q.on[z][at] = t;
    q.used[z][at] = wave & 255;
    q.fresh[z] |= 1u << at;
}

// ---- what a game asks of those after it, and the turns that hold each side's guess down
kernel void wave_ask(constant uint& r [[buffer(25)]], device WvHead& h [[buffer(26)]], device WvNode* nodes [[buffer(6)]],
                     device const float2* bounds [[buffer(7)]], device WvAsk* asks [[buffer(8)]], device const WvCell* cells [[buffer(12)]],
                     device uint* asked [[buffer(16)]], device const uint* act [[buffer(17)]], device const float* ests [[buffer(18)]],
                     device float* mixes [[buffer(19)]], device const uint* turns [[buffer(13)]], uint tid [[threadgroup_position_in_grid]], uint lane [[thread_index_in_simdgroup]]) {
    threadgroup float shared[WG + 1];
    if (tid >= h.l[r].each[0]) return;
    uint place = h.l[r].act_from + tid, id = act[place];
    device WvNode& q = nodes[id];
    const float eps = h.eps * r, less = h.eps * (r - 1);
    const uint work = q.made;
    WvMix mix[2];
    for (int z = 0; z < 2; z++) {
        for (int i = 0; i < WG; i++) mix[z].p[i] = 0;
        mix[z].replies = 0;
        if (!((work >> (1 + z)) & 1)) continue;
        const float sign = z == 0 ? 1.0f : -1.0f;
        const int n = q.n[z];
        const uint many = q.nt[1 - z];
        uint strip[WG];
        for (int i = 0; i < n; i++) strip[i] = q.strip[z][i];
        int steps;
        wv_best(mix[z], strip, n, many, sign, 0.1f * h.eps, cells, bounds, ests, shared, lane, steps);
        if (lane == 0) {
            atomic_fetch_add_explicit(&h.games, 1, memory_order_relaxed);
            atomic_fetch_add_explicit(&h.steps, steps, memory_order_relaxed);
        }
        // Of the other side's turns many can be as good as each other against the mix; which is good against all else only shows
        // when it is tried. So more than one is, those first that are good against the other guessed turns too.
        if (h.tries > 0 && mix[z].holds < (z == 0 ? q.b : -q.a) - eps) {
            float score = INFINITY;
            uint at = 0;
            for (uint k = lane; k < many; k += 32) {
                float is = 0, sum = 0;
                for (int i = 0; i < n; i++) {
                    float e = wv_side(cells, bounds, ests, strip[i] + k, sign);
                    is += mix[z].p[i] * e;
                    sum += e;
                }
                if (is > mix[z].holds + eps) continue;
                float mine = sum / n + 1e-3f * fract((k + 1) * 0.6180340f + h.wave * 0.7548777f);
                if (mine < score) {
                    score = mine;
                    at = k;
                }
            }
            for (uint t = 0; t < h.tries && mix[z].replies < WG; t++) {
                float m = simd_min(score);
                if (m == INFINITY) break;
                uint l = simd_min(score == m ? lane : 99u);
                mix[z].reply[mix[z].replies++] = simd_broadcast_first(simd_max(lane == l ? at : 0u));
                if (lane == l) score = INFINITY;
            }
        }
        if (r <= 2) continue;
        // what it seems to hold is to be proven, as far as it matters: each to be worth what it is likely to be,
        // less what there is to spare
        const float goal = min(mix[z].holds, z == 0 ? q.b : -q.a);
        for (uint k = lane; k < many; k += 32) {
            float lo = 0, is = 0;
            for (int i = 0; i < n; i++) {
                float p = mix[z].p[i];
                if (p == 0) continue;
                float2 v = wv_cell(cells, bounds, strip[i], k);
                lo += p * (z == 0 ? v.x : -v.y);
                is += p * wv_side(cells, bounds, ests, strip[i] + k, sign);
            }
            if (lo >= goal - eps) continue;
            float spare = max(is - goal, 0.0f);
            for (int i = 0; i < n; i++) {
                if (mix[z].p[i] == 0) continue;
                float2 v = wv_cell(cells, bounds, strip[i], k);
                if (v.y - v.x <= less) continue;
                float e = wv_est(cells, bounds, ests, strip[i] + k);
                if (z == 0) {
                    float need = max(e - spare, v.x);
                    if (v.x < need - less) wv_ask(asks, h, asked, cells, r, strip[i], k, need - 2 * less, need);
                } else {
                    float need = min(e + spare, v.y);
                    if (v.y > need + less) wv_ask(asks, h, asked, cells, r, strip[i], k, need, need + 2 * less);
                }
            }
        }
    }
    // (what all shots of a body have in common is no turn of its own: a shot of that body in its place)
    for (int z = 0; z < 2; z++) {
        for (int i = 0; i < mix[z].replies; i++) {
            device const uint* list = turns + q.list[1 - z];
            uint t = list[mix[z].reply[i]];
            if (((t >> 5) & 7) != 4) continue;
            uint at = 0xFFFFFFFF;
            for (uint k = lane; k < q.nt[1 - z] && at == 0xFFFFFFFF; k += 32) {
                if ((list[k] & 255) == ((t & 31) | 1 << 5)) at = k;
            }
            mix[z].reply[i] = simd_min(at);
        }
    }
    if (lane != 0) return;
    for (int z = 0; z < 2; z++) {
        for (int i = 0; i < WG; i++) {
            mixes[place * 2 * WG + z * WG + i] = mix[z].p[i];
            if (mix[z].p[i] > 0) q.used[z][i] = h.wave & 255;
        }
    }
    for (int z = 0; z < 2; z++) {
        for (int i = 0; i < mix[z].replies; i++) wv_new(q, 1 - z, mix[z].reply[i], mix[1 - z].p, h.wave);
    }
}

// ---- and back up: what the mixes hold now, for sure and likely
kernel void wave_worth(constant uint& r [[buffer(25)]], device WvHead& h [[buffer(26)]], device const WvNode* nodes [[buffer(6)]],
                       device float2* bounds [[buffer(7)]], device const WvCell* cells [[buffer(12)]], device const uint* act [[buffer(17)]],
                       device float* ests [[buffer(18)]], device const float* mixes [[buffer(19)]], uint tid [[threadgroup_position_in_grid]],
                       uint lane [[thread_index_in_simdgroup]]) {
    if (tid >= h.l[r].each[0]) return;
    uint place = h.l[r].act_from + tid, id = act[place];
    device const WvNode& q = nodes[id];
    float2 out = bounds[id];
    float is = 0;
    int sides = 0;
    for (int z = 0; z < 2; z++) {
        if (!((q.made >> (1 + z)) & 1)) continue;
        const float sign = z == 0 ? 1.0f : -1.0f;
        float p[WG], all = 0;
        for (int i = 0; i < WG; i++) {
            p[i] = mixes[place * 2 * WG + z * WG + i];
            all += p[i];
        }
        float sure = INFINITY, likely = INFINITY;
        for (uint k = lane; k < q.nt[1 - z]; k += 32) {
            float s = 0, size = 0, e = 0;
            for (int i = 0; i < WG; i++) {
                if (p[i] == 0) continue;
                float2 v = wv_cell(cells, bounds, q.strip[z][i], k);
                float a = z == 0 ? v.x : -v.y;
                s += p[i] * a;
                size += p[i] * abs(a);
                e += p[i] * wv_side(cells, bounds, ests, q.strip[z][i] + k, sign);
            }
            // (all that was rounded, taken against it)
            sure = min(sure, (s - (WG + 6) * 1.2e-7f * size) / all);
            likely = min(likely, e / all);
        }
        sure = simd_min(sure);
        if (z == 0) {
            out.x = max(out.x, sure);
        } else {
            out.y = min(out.y, -sure);
        }
        is += sign * simd_min(likely);
        sides++;
    }
    if (lane != 0) return;
    bounds[id] = out;
    ests[id] = clamp(is / sides, out.x, out.y);
}
#endif
