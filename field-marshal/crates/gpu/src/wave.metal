#ifdef WAVE
// ---------------------------------------------------------------- whole games, all at once
//
// Every position met is kept once, with a floor and a ceiling of its worth and a guess of the few
// turns each side needs there. In one wave all that is asked for goes down through the ticks (each
// guessed turn against every turn of the other side, the positions that are new) and all answers come
// back up: a floor is what one side's guess holds against every turn of the other, a ceiling likewise.
// Nothing waits for anything within a wave, and what is known is true at any time.

#define WG 16   // turns in a guess
#define WT 68   // turns: 17 moves (none, 8 steps, 8 dashes) with nothing, a shot, the repulsor, frost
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
    uint strip[2][WG];     // each guessed turn's cells against every turn of the other
    uint legal[2][3];      // the turns there are, a bit each
    ushort n[2];           // turns in the guess, ours and theirs
    ushort fresh[2];       // those whose cells are not there yet
    uchar on[2][WG], used[2][WG];   // which turns, and the last wave each was in the mix
    uint made;
};
static_assert(sizeof(WvNode) == 236, "WvNode");
struct WvAsk {
    atomic_int a, b;       // times 65536
    atomic_uint wave;
    uint pad;
};
struct WvStrip {
    uint node, turn;       // bit 8: it is theirs
};
struct WvCell {
    uint child;
    short gain, pad;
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
};
struct WvHead {
    WvLayer l[17];
    atomic_uint nodes, lasts, strips, bad, full;
    uint wave;
    // room: positions, slots of the table less one, positions asked for in a layer, cells played in one,
    // strips, new positions in one
    // (nmid: from there on they are last ticks, numbered from the end)
    uint nmax, mask, lmax, cmax, smax, mmax, nmid;
    uint roots, depth;
    float eps;
    // how often no solution of a small game was found in the steps there are, and the steps in all
    atomic_uint slow, steps, games;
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

// Turn t of fighter i: its shot and its frost are aimed at the tile the other stands on.
inline Turn wv_turn(thread const Ctx& c, thread const Win& W, int i, uint t) {
    int b = (int)(t >> 2), k = (int)(t & 3);
    Turn u;
    u.mv = b >= 1 && b <= 8 ? b - 1 : -1;
    u.dash = b >= 9 ? b - 9 : -1;
    u.akind = k == 0 ? 0 : 4;
    u.aid = k == 1 ? W.w->gun_at : k == 2 ? W.w->burst_at : k == 3 ? W.w->frost_at : 0;
    u.tx = c.s.f[1 - i].px;
    u.ty = c.s.f[1 - i].py;
    return u;
}
// The turns there are, r ticks from the end; those that can do nothing more than others are left out.
inline void wv_legal(thread const Ctx& c, thread const Win& W, thread const WLook& l, int i, int rr, device uint* legal) {
    thread const GFighter& f = c.s.f[i];
    thread const GFighter& o = c.s.f[1 - i];
    uint m[3] = {1, 0, 0};
    if (f.state == IDLE && f.alive && o.alive) {
        int apart = cheb(f.px, f.py, o.px, o.py);
        uint kinds = 1;
        if (l.s[i].gun == 0 && W.w->gun_at >= 0 && apart <= l.s[i].far[1] + l.s[1 - i].hit[rr] + W.w->gun_far * rr + 1) kinds |= 2;
        if (l.s[i].burst == 0 && W.w->burst_at >= 0 && apart <= l.s[i].far[1] + l.s[1 - i].far[1] + 1) kinds |= 4;
        if (l.s[i].frost == 0 && W.w->frost_at >= 0 && rr > W.w->late && apart <= l.s[i].far[1] + W.w->frost_far) kinds |= 8;
        m[0] = kinds;
        for (int b = 1; b < 17; b++) {
            bool can = b < 9 ? f.cd_move <= 0 && !step_blocked(c, f.px, f.py, b - 1) : f.cd_dash <= 0;
            if (can) m[b >> 3] |= kinds << (4 * (b & 7));
        }
    }
    for (int k = 0; k < 3; k++) legal[k] = m[k];
}

// Plays turn `t` of one side against the one the strip is of; false: the port cannot.
inline bool wv_tick(thread Ctx& c, thread const Win& W, device const WvState& s, uint turn, uint t, thread int& gain) {
    wv_load(c, s);
    int x = s.x, before = lead(c, x);
    bool theirs = (turn >> 8) != 0;
    uint a = theirs ? t : turn & 255, b = theirs ? turn & 255 : t;
    Turn u[2];
    u[x] = wv_turn(c, W, x, a);
    u[1 - x] = wv_turn(c, W, 1 - x, b);
    step(c, u[0], u[1], 0);
    gain = lead(c, x) - before;
    return c.flags == 0;
}
inline uint wv_slot(ulong a) { return (uint)((a * 0x9E3779B97F4A7C15UL) >> 32); }

// ---- a new wave: what is not known well enough yet of the positions it is all about
kernel void wave_reset(device WvHead& h [[buffer(26)]], device const float2* bounds [[buffer(7)]], device WvAsk* asks [[buffer(8)]],
                       device uint* asked [[buffer(16)]], uint gid [[thread_position_in_grid]]) {
    if (gid != 0) return;
    h.wave += 1;
    for (int k = 0; k < 17; k++) {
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
}

// ---- layer r: which of those asked for need work, and the cells that are missing there
kernel void wave_begin(WV_WORLD, device const WvState* states [[buffer(4)]], device WvNode* nodes [[buffer(6)]],
                       device const float2* bounds [[buffer(7)]], device WvAsk* asks [[buffer(8)]], device WvStrip* strips [[buffer(11)]],
                       device uint* work [[buffer(13)]], device const uint* asked [[buffer(16)]], device uint* act [[buffer(17)]],
                       uint tid [[thread_position_in_grid]]) {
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
        device const WvState& s = states[id];
        WV_CTX(c, W, s.world)
        wv_load(c, s);
        WLook k;
        look(c, W, (int)r, k);
        int x = s.x;
        wv_legal(c, W, k, x, (int)r, q.legal[0]);
        wv_legal(c, W, k, 1 - x, (int)r, q.legal[1]);
        for (int z = 0; z < 2; z++) {
            q.n[z] = 1;
            q.fresh[z] = 1;
            q.on[z][0] = 0;
            q.used[z][0] = 0;
            q.strip[z][0] = NONE;
        }
        q.made = 1;
    }
    q.a = a;
    q.b = b;
    for (int z = 0; z < 2; z++) {
        uint m[3] = {q.legal[1 - z][0], q.legal[1 - z][1], q.legal[1 - z][2]};
        uint nc = popcount(m[0]) + popcount(m[1]) + popcount(m[2]);
        for (uint f = q.fresh[z]; f != 0; f &= f - 1) {
            int i = (int)ctz(f);
            uint s = q.strip[z][i];
            if (s == NONE) {
                s = atomic_fetch_add_explicit(&h.strips, 1, memory_order_relaxed);
                if (s >= h.smax) {
                    atomic_fetch_or_explicit(&h.full, 1, memory_order_relaxed);
                    return;
                }
                q.strip[z][i] = s;
            }
            strips[s] = WvStrip{id, (uint)q.on[z][i] | (uint)z << 8};
            uint at = wv_add(l.cells, nc);
            if (at + nc > h.cmax) {
                atomic_fetch_or_explicit(&h.full, 2, memory_order_relaxed);
                for (uint k = at; k < h.cmax; k++) work[k] = NONE;
                return;
            }
            for (int k = 0; k < 3; k++) {
                for (uint w = m[k]; w != 0; w &= w - 1) work[at++] = s << 7 | (uint)(32 * k + ctz(w));
            }
        }
        q.fresh[z] = 0;
    }
    uint at = wv_add(l.act, 1);
    act[r * h.lmax + at] = id;
}

// ---- the cells: a tick is played, and the position it leads to looked up
kernel void wave_play(WV_WORLD, device const WvState* states [[buffer(4)]], device const ulong2* keys [[buffer(9)]],
                      device const uint* table [[buffer(10)]], device const WvStrip* strips [[buffer(11)]], device WvCell* cells [[buffer(12)]],
                      device const uint* work [[buffer(13)]], device WvMiss* misses [[buffer(14)]], uint tid [[thread_position_in_grid]]) {
    device WvLayer& l = h.l[r];
    if (tid >= wv_n(l.cells, h.cmax) || work[tid] == NONE) return;
    uint t = work[tid] & 127, strip = work[tid] >> 7, cell = strip * WT + t;
    WvStrip of = strips[strip];
    device const WvState& s = states[of.node];
    uint world = s.world, x = s.x;
    WV_CTX(c, W, world)
    int gain;
    WvCell o = WvCell{NONE, 0, 0};
    bool fine = wv_tick(c, W, s, of.turn, t, gain);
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
                    if (m >= h.mmax) {
                        atomic_fetch_or_explicit(&h.full, 4, memory_order_relaxed);
                        o.child = BAD;
                    } else {
                        misses[m] = WvMiss{{key.a, key.b}, cell, m, 0, 0};
                    }
                }
            }
        }
    }
    if (c.flags != 0) {
        atomic_fetch_add_explicit(&h.bad, 1, memory_order_relaxed);
        o = WvCell{BAD, 0, 0};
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
                      device const uint* born [[buffer(15)]], uint tid [[thread_position_in_grid]]) {
    device WvLayer& l = h.l[r];
    if (tid >= wv_n(l.born, h.mmax)) return;
    device const WvMiss& m = misses[born[tid]];
    uint t = m.cell % WT, n = m.node;
    WvStrip of = strips[m.cell / WT];
    device const WvState& s = states[of.node];
    uint world = s.world, x = s.x;
    WV_CTX(c, W, world)
    int gain;
    wv_tick(c, W, s, of.turn, t, gain);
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
    table[m.slot] = n + 1;
}

kernel void wave_link(constant uint& r [[buffer(25)]], device WvHead& h [[buffer(26)]], device WvCell* cells [[buffer(12)]],
                      device const WvMiss* misses [[buffer(14)]], uint tid [[thread_position_in_grid]]) {
    if (tid >= wv_n(h.l[r].miss, h.mmax)) return;
    cells[misses[tid].cell].child = misses[misses[tid].rep].node;
}

// ---- small games
//
// The worth of the table m (rows ours: more is better) and a best mix for each side, by the simplex on
// the whole table. Whatever goes wrong here, the bounds are worked out from the mixes afterwards.
inline float wv_solve(thread const float* m, int na, int nb, thread float* p, thread float* q, thread int& steps) {
    float low = INFINITY, top = -INFINITY;
    for (int i = 0; i < na; i++) {
        for (int j = 0; j < nb; j++) {
            low = min(low, m[i * WG + j]);
            top = max(top, m[i * WG + j]);
        }
    }
    for (int i = 0; i < WG; i++) p[i] = q[i] = 0;
    steps = 0;
    if (top - low < 1e-6f || (na == 1 && nb == 1)) {
        p[0] = q[0] = 1;
        return low;
    }
    float t[(WG + 1) * (WG + 2)];
    uchar row[WG], col[WG];
    const float scale = 1.0f / (top - low);
    const int w = WG + 2;
    for (int i = 0; i < na; i++) {
        for (int j = 0; j < nb; j++) t[i * w + j] = fma(m[i * WG + j] - low, scale, 1.0f);
        // (no two rows' limits the same, so that none give way at once; and the true ones beside)
        t[i * w + nb] = 1.0f + 1e-5f * fract(i * 0.6180340f + 0.1f);
        t[i * w + nb + 1] = 1.0f;
        row[i] = 128 + i;
    }
    for (int j = 0; j < nb; j++) {
        t[na * w + j] = -1.0f;
        col[j] = j;
    }
    t[na * w + nb] = 0.0f;
    t[na * w + nb + 1] = 0.0f;
    for (; steps < 48; steps++) {
        int a = -1, b = -1;
        float best = -1e-6f;
        for (int j = 0; j < nb; j++) {
            float v = t[na * w + j];
            if (v < best) {
                best = v;
                b = j;
            }
        }
        if (b < 0) break;
        float ratio = INFINITY;
        for (int i = 0; i < na; i++) {
            float v = t[i * w + b];
            if (v > 1e-5f) {
                float k = max(t[i * w + nb], 0.0f) / v;
                if (k < ratio) {
                    ratio = k;
                    a = i;
                }
            }
        }
        if (a < 0) break;
        const float inv = 1.0f / t[a * w + b];
        for (int j = 0; j <= nb + 1; j++) t[a * w + j] *= inv;
        for (int i = 0; i <= na; i++) {
            if (i == a) continue;
            const float f = t[i * w + b];
            t[i * w + b] = 0.0f;
            for (int j = 0; j <= nb + 1; j++) t[i * w + j] = fma(-f, t[a * w + j], t[i * w + j]);
            t[i * w + b] = -f * inv;
        }
        t[a * w + b] = inv;
        uchar s = row[a];
        row[a] = col[b];
        col[b] = s;
    }
    float sp = 0, sq = 0;
    for (int i = 0; i < na; i++) {
        if (row[i] < 128) {
            float v = t[i * w + nb + 1];
            v = v > 1e-6f ? v : 0.0f;
            q[row[i]] = v;
            sq += v;
        }
    }
    for (int j = 0; j < nb; j++) {
        if (col[j] >= 128) {
            float v = t[na * w + j];
            v = v > 1e-6f ? v : 0.0f;
            p[col[j] - 128] = v;
            sp += v;
        }
    }
    if (!(sp > 0)) p[0] = sp = 1;
    if (!(sq > 0)) q[0] = sq = 1;
    for (int i = 0; i < na; i++) p[i] /= sp;
    for (int j = 0; j < nb; j++) q[j] /= sq;
    // (what the table says it comes to)
    float v = 0;
    for (int i = 0; i < na; i++) {
        if (p[i] == 0) continue;
        for (int j = 0; j < nb; j++) v += p[i] * q[j] * (m[i * WG + j] - low);
    }
    return v + low;
}

inline float2 wv_cell(device const WvCell* cells, device const float2* bounds, uint strip, uint t) {
    WvCell o = cells[strip * WT + t];
    float g = o.gain;
    if (o.child == NONE) return float2(g, g);
    if (o.child >= WAITS) return float2(-1000, 1000);
    return bounds[o.child] + g;
}
inline void wv_ask(device WvAsk* asks, device WvHead& h, device uint* asked, device const WvCell* cells, uint r, uint strip, uint t, float a, float b) {
    WvCell o = cells[strip * WT + t];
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

// Puts a turn into a side's guess, in place of one that was not in the mix for longest if there is no room.
inline void wv_new(device WvNode& q, int z, uint t, thread const float* mix, uint wave) {
    int at = q.n[z];
    if (at == WG) {
        int old = -1;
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
        q.strip[z][at] = NONE;
        q.n[z] = at + 1;
    }
    q.on[z][at] = t;
    q.used[z][at] = wave & 255;
    q.fresh[z] |= 1 << at;
}

// ---- what a game asks of those after it, and the turn that beats each side's guess most
kernel void wave_ask(constant uint& r [[buffer(25)]], device WvHead& h [[buffer(26)]], device WvNode* nodes [[buffer(6)]],
                     device const float2* bounds [[buffer(7)]], device WvAsk* asks [[buffer(8)]], device const WvCell* cells [[buffer(12)]],
                     device uint* asked [[buffer(16)]], device const uint* act [[buffer(17)]], uint tid [[thread_position_in_grid]]) {
    if (tid >= wv_n(h.l[r].act, h.lmax)) return;
    uint id = act[r * h.lmax + tid];
    device WvNode& q = nodes[id];
    float2 mine = bounds[id];
    float eps = h.eps * r, less = h.eps * (r - 1);
    int n[2] = {q.n[0], q.n[1]};
    uint on[2][WG], strip[2][WG];
    for (int z = 0; z < 2; z++) {
        for (int i = 0; i < n[z]; i++) {
            on[z][i] = q.on[z][i];
            strip[z][i] = q.strip[z][i];
        }
    }
    float m[WG * WG], mix[2][WG];
    for (int i = 0; i < n[0]; i++) {
        for (int j = 0; j < n[1]; j++) {
            float2 v = wv_cell(cells, bounds, strip[0][i], on[1][j]);
            m[i * WG + j] = (v.x + v.y) * 0.5f;
        }
    }
    int steps;
    float v = wv_solve(m, n[0], n[1], mix[0], mix[1], steps);
    atomic_fetch_add_explicit(&h.games, 1, memory_order_relaxed);
    atomic_fetch_add_explicit(&h.steps, steps, memory_order_relaxed);
    if (steps >= 48) atomic_fetch_add_explicit(&h.slow, 1, memory_order_relaxed);
    float t = clamp(v, max(q.a, mine.x), max(max(q.a, mine.x), min(q.b, mine.y)));
    // the guess against the guess: all of it
    for (int i = 0; i < n[0] && r > 2; i++) {
        if (mix[0][i] == 0) continue;
        for (int j = 0; j < n[1]; j++) {
            if (mix[1][j] == 0) continue;
            float2 k = wv_cell(cells, bounds, strip[0][i], on[1][j]);
            if (k.y - k.x > less) wv_ask(asks, h, asked, cells, r, strip[0][i], on[1][j], -FULL, FULL);
        }
    }
    // each guess against all else: (z: whose guess; what is good for it counts up)
    for (int z = 0; z < 2; z++) {
        float sign = z == 0 ? 1.0f : -1.0f, goal = sign * t, worst = INFINITY;
        uint add = NONE;
        for (int w = 0; w < 3; w++) {
            for (uint l = q.legal[1 - z][w]; l != 0; l &= l - 1) {
                uint k = (uint)(32 * w) + ctz(l);
                float lo = 0, hi = 0;
                for (int i = 0; i < n[z]; i++) {
                    if (mix[z][i] == 0) continue;
                    float2 v = wv_cell(cells, bounds, strip[z][i], k);
                    if (z == 1) v = -v.yx;
                    lo += mix[z][i] * v.x;
                    hi += mix[z][i] * v.y;
                }
                if (lo >= goal - eps) continue;
                bool has = false;
                for (int j = 0; j < n[1 - z]; j++) has = has || on[1 - z][j] == k;
                if (hi < goal - eps && !has) {
                    if (hi < worst) {
                        worst = hi;
                        add = k;
                    }
                    continue;
                }
                if (r <= 2) continue;
                float share = hi - lo > 1e-6f ? clamp((goal - lo) / (hi - lo), 0.0f, 1.0f) : 0.5f;
                for (int i = 0; i < n[z]; i++) {
                    if (mix[z][i] == 0) continue;
                    float2 v = wv_cell(cells, bounds, strip[z][i], k);
                    if (v.y - v.x <= less) continue;
                    if (z == 1) v = -v.yx;
                    float need = v.x + (v.y - v.x) * share;
                    if (z == 0) {
                        wv_ask(asks, h, asked, cells, r, strip[z][i], k, need - 2 * less, need);
                    } else {
                        wv_ask(asks, h, asked, cells, r, strip[z][i], k, -need, -need + 2 * less);
                    }
                }
            }
        }
        if (add != NONE) wv_new(q, 1 - z, add, mix[1 - z], h.wave);
    }
    for (int z = 0; z < 2; z++) {
        for (int i = 0; i < n[z]; i++) {
            if (mix[z][i] > 0 && !((q.fresh[z] >> i) & 1)) q.used[z][i] = h.wave & 255;
        }
    }
}

// ---- and back up: the floor and the ceiling
kernel void wave_worth(constant uint& r [[buffer(25)]], device WvHead& h [[buffer(26)]], device const WvNode* nodes [[buffer(6)]],
                       device float2* bounds [[buffer(7)]], device const WvCell* cells [[buffer(12)]], device const uint* act [[buffer(17)]],
                       uint tid [[thread_position_in_grid]]) {
    if (tid >= wv_n(h.l[r].act, h.lmax)) return;
    uint id = act[r * h.lmax + tid];
    device const WvNode& q = nodes[id];
    int n[2] = {0, 0};
    uint on[2][WG], strip[2][WG];
    for (int z = 0; z < 2; z++) {
        for (int i = 0; i < q.n[z]; i++) {
            if ((q.fresh[z] >> i) & 1) continue;
            on[z][n[z]] = q.on[z][i];
            strip[z][n[z]++] = q.strip[z][i];
        }
    }
    // (besides the best for the floors and the best for the ceilings the mixes `wave_ask` goes by: of mixes as good as each
    // other against the guess only one may hold against all the rest, and it is the one that was asked about)
    float m[WG * WG], mix[2][WG], mid[2][WG];
    int steps;
    for (int i = 0; i < n[0]; i++) {
        for (int j = 0; j < n[1]; j++) {
            float2 v = wv_cell(cells, bounds, strip[0][i], on[1][j]);
            m[i * WG + j] = (v.x + v.y) * 0.5f;
        }
    }
    wv_solve(m, n[0], n[1], mid[0], mid[1], steps);
    float2 out = bounds[id];
    for (int z = 0; z < 2; z++) {
        for (int i = 0; i < n[0]; i++) {
            for (int j = 0; j < n[1]; j++) {
                float2 v = wv_cell(cells, bounds, strip[0][i], on[1][j]);
                m[i * WG + j] = z == 0 ? v.x : v.y;
            }
        }
        wv_solve(m, n[0], n[1], mix[0], mix[1], steps);
        float worst[2] = {INFINITY, INFINITY};
        for (int w = 0; w < 3; w++) {
            for (uint l = q.legal[1 - z][w]; l != 0; l &= l - 1) {
                uint k = (uint)(32 * w) + ctz(l);
                float s[2] = {0, 0}, size[2] = {0, 0}, all[2] = {0, 0};
                for (int i = 0; i < n[z]; i++) {
                    if (mix[z][i] == 0 && mid[z][i] == 0) continue;
                    float2 v = wv_cell(cells, bounds, strip[z][i], k);
                    float a = z == 0 ? v.x : -v.y;
                    for (int c = 0; c < 2; c++) {
                        float p = c == 0 ? mix[z][i] : mid[z][i];
                        s[c] += p * a;
                        size[c] += p * abs(a);
                        all[c] += p;
                    }
                }
                // (all that was rounded, taken against it)
                for (int c = 0; c < 2; c++) worst[c] = min(worst[c], (s[c] - (WG + 6) * 1.2e-7f * size[c]) / all[c]);
            }
        }
        float best = max(worst[0], worst[1]);
        if (z == 0) {
            out.x = max(out.x, best);
        } else {
            out.y = min(out.y, -best);
        }
    }
    bounds[id] = out;
}
#endif
