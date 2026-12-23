#ifdef WAVE
// ---------------------------------------------------------------- whole games, all at once
//
// Every position met is kept once, with a floor and a ceiling of its worth and a guess of the few
// turns each side needs there. In one wave all that is asked for goes down through the ticks (each
// guessed turn against every turn of the other side, the positions that are new) and all answers come
// back up: a floor is what one side's guess holds against every turn of the other, a ceiling likewise.
// Nothing waits for anything within a wave, and what is known is true at any time.

#define WG 32   // turns in a guess
#define WX 2048   // shots of the other side that have cells of their own, at most (`WvNode.xat`)
// Such a shot: its place in the list; the last wave it was needed (8 bits); to be played against the mix; its positions to be proven all
// the way, for what they say about other shots; what is known rests on a plan made for it
#define XSHOT 0xFFFFu
#define XWAVE 16
#define XNEED (1u << 24)
#define XFULL (1u << 25)
#define XREST (1u << 26)
#define XUSED (1u << 27)
#define WP TP
// (NONE: a cell's worth is all in its gain; duo.metal has it)
constant uint BAD = 0xFFFFFFFE, WAITS = 0xFFFFFFFD;
// (a shot with cells of its own that is not played against this turn: what the cell `where` places before says stands for it, that of
// the same body without a shot in the air)
constant uint LATER = 0xFFFFFFFC;
constant float FULL = 30000;
// (of `ests`: nobody has tried yet)
#define UNTRIED 20000.0f
inline bool untried(float e) { return abs(e) > 0.5f * UNTRIED; }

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
    uchar pic, none;       // (the picture it is known by: `win_key`)
    WvF f[2];
    WvP p[WP];
    WvA a[GA];
    short respawn[NPADS];
};
static_assert(sizeof(WvF) == 18 && sizeof(WvP) == 12 && sizeof(WvA) == 10, "WvF");
static_assert(sizeof(WvState) == 104 + 12 * WP, "WvState");

#define WKEPT 8
struct WvNode {
    float a, b;            // what is asked in this wave: only worths between the two matter
    // Each guessed turn has a strip of cells: one for each of the other side's turns that aims no shot (among them, for each
    // body that can shoot, the gun used without a shot in the air), then one for each of its shots that is looked at
    // by itself. What all other shots can do is known in bulk.
    // (all that in a place of its own: `WvGuess`)
    uint list[2];          // where each side's turns begin in the lists, and how many there are, and are no shot (those first)
    ushort nt[2], few[2];
    ushort n[2], nx[2];    // turns in the guess, ours and theirs, and shots looked at by themselves
    ushort xcap[2], ccap[2], xdone[2];    // the room for a side's shots, in `extras` and in the other's strips, and how many have cells
    uint fresh[2];         // those whose cells are not there yet
    uint xat[2];           // a side's shots that are looked at by themselves: where in `extras`
    uint full[2];          // the gun used without a shot, by body: like XFULL
    uint made;             // 1: there is a guess; 2 and 4: our floor, their ceiling is worked on in this wave
    float hope[2];         // what each side's guess could come to (as a worth to us), if all it hopes for were so (`ests`)
    uint now;              // how often it was worked on
    uchar firm[4];         // how often in a row each side's mix has stood what it was held against (`wave_ask`)
    // The same position without the shots in the air (NONE: there are none, or nothing can happen without them), the picture it is
    // known by there, and from bit 3 on whether ours, theirs could die if hit by one of those shots; and whether this position is worked on by
    // itself: only if what is known without the shots does not do (`wave_veil`).
    uint base;
    // (`next`: one more than the number of the next position worked on that is the same without shots, 0: none; the first such is
    // `next` of the one without, whose `opened` is the last time one was taken on)
    uint veil, opened, next;
    // Kin: positions that are the same but for the timers (`wave_kin`). The key all of them have, each side's timers (5 bits each, 4 of
    // them the ticks), the first of them in the table (NONE: it is not on a list), the one after this on its list and that list's
    // beginning (one more than the number), and the picture that key was made in.
    uint kin_key[4], timers[2], kin, kin_next, kin_first, kin_pic;
    float wide;            // how far apart its floor and ceiling were before anything was known
    // (of one without what is in the air: in how many passes some with it had to be worked on, and how many there are)
    uint calls, many;
    float first;           // (and its floor then)
    // When (`WvHead.turn`) something new was last known of this one or of one that has it as its base, and when this one last took what is
    // known without the shots; the same for kin: of any on the list this one is the head of, and when this one last looked through its list.
    uint news, took, kin_news, kin_took;
    uint told;             // when what is known without the shots last told much of this one
    uint spare[2];         // (its ticks to go; and 1: it has no lists yet, and nobody has asked for them)
    uint guess;            // where its guess is, from here on in steps of 64 bytes (0: it has none; only those that are worked on do)
    // The mix behind each side's floor (their ceiling): which turns, and how likely of 65535 (0: none; the likeliest eight if there are more).
    ushort best[2][WKEPT], odds[2][WKEPT];
};
static_assert(sizeof(WvNode) == 192 + 8 * WKEPT && sizeof(WvNode) % 64 == 0, "WvNode");
struct WvGuess {           // (behind all positions, in the same buffer)
    uint strip[2][WG];
    ushort on[2][WG];      // which turns
    float mix[2][WG];      // the last mix
    uchar used[2][WG];     // and the last wave each was in the mix
};
static_assert(sizeof(WvGuess) == 22 * WG && sizeof(WvGuess) % 64 == 0, "WvGuess");
inline device WvGuess& wv_g(device WvNode& q) { return *(device WvGuess*)((device uchar*)&q + 64 * (ulong)q.guess); }
inline device const WvGuess& wv_g(device const WvNode& q) { return *(device const WvGuess*)((device const uchar*)&q + 64 * (ulong)q.guess); }
// Something new is known of position `id`: for those with shots in the air that rest on the same one, and for its kin.
inline void wv_news(device const WvNode* nodes, uint id, uint turn) {
    device WvNode* to = (device WvNode*)nodes;
    const uint base = nodes[id].base, kin = nodes[id].kin;
    to[id].news = turn;
    if (base != 0xFFFFFFFF) to[base].news = turn;
    if (kin != 0xFFFFFFFF) to[kin].kin_news = turn;
}
struct WvAsk {
    atomic_int a, b;       // times 65536
    atomic_uint wave;
    float aim;             // (`wave_reset`)
};
struct WvStrip {
    uint node, turn;       // bit 31: it is theirs
    uint at, none;         // where its cells begin
};
struct WvCell {
    uint child;            // (until it is played, and while its position is being made: the strip)
    short gain;
    ushort turn;           // the other side's
    // How far both have come, ours and theirs (x and y plus 8, 4 bits each), the picture (3 bits) the position they come to is
    // known by; from bit 20 on: ours, theirs cannot be hit in this tick, ours, theirs hits with power; what is left takes no game;
    // nothing can happen any more; ours, theirs could die with one more hit; from bit 28 on what was done with the gun (0 nothing, 1 a shot, 2 used without one), ours and theirs
    uint where;
    uint moved;            // like the first 16 bits of `where`, before anything was pushed: a shot is aimed from there; bits 16 and 17: ours,
                           // theirs may have power in what is left; 18 and 19: ours, theirs could be healed up to full, so that a hit may take less than it does
};
struct WvTodo {
    uint cell, strip;
};
struct WvMiss {
    ulong k[2];
    uint cell, rep, node, slot;    // (bit 31 of `cell`: `BARE`)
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
    atomic_uint cused;      // cells given out
    uint tmax;              // cells that can be played in a wave
    uint lasts_at;          // where the chances of last ticks begin in `fields` (`fl_last`)
    uint tries;             // turns put into a guess at once beside those the mixes ask for
    atomic_uint xgiven;     // room for shots looked at by themselves (`extras`): given out, and in all
    uint xmax;
    uint rosy, tell;        // (for trying out)
    uint shots;             // its own shots put into a guess at once (`wave_tell`)
    uint cols;              // turns of the other side a mix is proven against at once (`wave_ask`)
    uint jobs[3], plans[3], jmax;   // groups on the list, of `wave_shots` and `wave_plan`, and the room
    uint turn;              // goes up whenever a layer is gone through
    uint lazy;              // (for trying out)
    uint stamp[17];         // of a layer's list of what is asked: its `turn`
    uint veils;             // (for trying out)
    // positions that wait for a list (`lists.metal`), and the room; the tables of lists and of what a solve with a tick less came to
    atomic_uint n_lack;
    uint lack_max, lists_mask, hints_mask;
    atomic_uint hints_n, hinted;
    // the last wave in which a cell was played, waves in which something was asked, and by ticks to go: positions worked on, cells, new ones
    uint played, waves, sum[17][3];
    uint lifts[3];          // groups of `wave_lift`
    uint opens[3];          // and of `wave_open`
    atomic_uint heap;       // room for chances of plans (`fl_room`): given out, and in all
    uint heap_max;
    atomic_uint odd;        // mixes that came out as no numbers at all (nothing is taken from those)
    uint fresh;             // `heap` before `wave_lift`: plans from there on are being written in it (`fl_seen`)
    uint only;              // 1: of the first positions no more is asked than whether they are worth `goal`
    float goal;
    uint window, patience;  // so many of the first positions at a time, each for so many waves at the most (0: all, for as long as it goes)
    atomic_uint guesses;    // places for guesses: given out, and in all
    uint gmax;
    uint eager;             // 1: lists are asked for when a position is made
};
// (a new position that is the one a cell leads to without the shots in the air)
constant uint BARE = 0x80000000;
// (an entry of the table that is the first of its kin, by `kin_key`)
constant uint KIN = 0x40000000;

// How near a floor and a ceiling are to be with `d` ticks to go: each tick adds its part to what the positions after leave open.
// (the compiler takes it that all are numbers)
inline bool wv_number(float x) { return (as_type<uint>(x) & 0x7F800000) != 0x7F800000; }
inline float wv_eps(device const WvHead& h, uint d) { return h.eps * (1 + 0.8f * ((float)d - 2)); }
inline uint wv_add(device WvCount& c, uint k) {
    uint i = atomic_fetch_add_explicit(&c.n, k, memory_order_relaxed);
    uint g = (i + k + 31) / 32 - (i + 31) / 32;
    if (g != 0) atomic_fetch_add_explicit(&c.groups, g, memory_order_relaxed);
    return i;
}
// Room for the guess of position `id`. False: there is no more.
inline bool wv_new_guess(device WvHead& h, device WvNode& q, uint id) {
    if (q.guess != 0) return true;
    const uint g = atomic_fetch_add_explicit(&h.guesses, 1, memory_order_relaxed);
    if (g >= h.gmax) {
        atomic_fetch_or_explicit(&h.full, 32768, memory_order_relaxed);
        return false;
    }
    q.guess = (h.nmid - id) * (sizeof(WvNode) / 64) + g * (sizeof(WvGuess) / 64);
    return true;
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
// What is asked of the first positions: is it worth `aim` at least, is it worth that at most (what it seemed to be with a tick less)?
// When the one is known, whether it is no more than that, or at least what it seems to be now.
kernel void wave_reset(device WvHead& h [[buffer(26)]], device const float2* bounds [[buffer(7)]], device WvAsk* asks [[buffer(8)]],
                       device uint* asked [[buffer(16)]], device const float2* ests [[buffer(18)]], uint gid [[thread_position_in_grid]]) {
    if (gid != 0) return;
    h.wave += 1;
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
    for (uint i = 0; i < h.roots && (h.window == 0 || n < h.window); i++) {
        const float eps = wv_eps(h, h.depth), lo = bounds[i].x, hi = bounds[i].y;
        if (hi - lo <= 2 * eps) continue;
        float a = h.only != 0 ? h.goal : asks[i].aim, b = a;
        if (h.only != 0 && (lo >= a - eps || hi <= a + eps)) continue;
        if (lo >= a - eps) {
            // (theirs is to come as near as is asked for, and no nearer)
            a = min(lo + 0.9f * eps, 0.5f * (lo + hi));
            b = max(a + 2 * eps, min(untried(ests[i].y) ? lo + 0.5f : ests[i].y, hi));
        } else if (hi <= a + eps) {
            b = max(hi - 0.9f * eps, 0.5f * (lo + hi));
            a = min(b - 2 * eps, max(untried(ests[i].x) ? hi - 0.5f : ests[i].x, lo));
        }
        if (h.patience != 0 && atomic_fetch_add_explicit(&asks[i].wave, 1, memory_order_relaxed) >= h.patience) continue;
        atomic_store_explicit(&asks[i].a, (int)(clamp(a, -FULL, FULL) * 65536), memory_order_relaxed);
        atomic_store_explicit(&asks[i].b, (int)(clamp(b, -FULL, FULL) * 65536), memory_order_relaxed);
        asked[h.depth * h.lmax + n++] = i;
    }
    if (n > 0) wv_add(h.l[h.depth].asked, n);
    h.l[h.depth].from = 0;
    h.l[h.depth].act_from = 0;
}

// ---- a layer is gone through (once more, maybe: before what is above it goes on)
kernel void wave_clear(constant uint& r [[buffer(25)]], device WvHead& h [[buffer(26)]], uint gid [[thread_position_in_grid]]) {
    if (gid != 0) return;
    h.turn += 1;
    h.stamp[r - 1] = h.turn;
    h.lifts[0] = 0;
    h.lifts[1] = h.lifts[2] = 1;
    h.opens[0] = 0;
    h.opens[1] = h.opens[2] = 1;
    device WvLayer& l = h.l[r];
    l.part = l.all_miss = l.all_born = 0;
    device WvCount* c[5] = {&h.l[r - 1].asked, &l.act, &l.cells, &l.miss, &l.born};
    for (int i = 0; i < 5; i++) {
        atomic_store_explicit(&c[i]->n, 0, memory_order_relaxed);
        atomic_store_explicit(&c[i]->groups, 0, memory_order_relaxed);
    }
}

// ---- the next part of a layer's cells, and what it takes; the first time also where the next layer's begin
kernel void wave_part(constant uint& r [[buffer(25)]], device WvHead& h [[buffer(26)]], uint gid [[thread_position_in_grid]]) {
    if (gid != 0) return;
    device WvLayer& l = h.l[r];
    // (a cell can lead to two new positions: with the shots in the air and without)
    const uint most = r > 2 ? h.mmax / 2 : h.mmax;
    uint n = min(atomic_load_explicit(&l.cells.n, memory_order_relaxed), h.tmax - l.from), done = min(l.part * most, n);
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
    h.now_n = min(n - done, most);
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
kernel void wave_begin(constant uint& r [[buffer(25)]], device const WvState* states [[buffer(4)]], device WvHead& h [[buffer(26)]], device WvNode* nodes [[buffer(6)]],
                       device const float2* bounds [[buffer(7)]], device WvAsk* asks [[buffer(8)]], device const uint* asked [[buffer(16)]], device uint* act [[buffer(17)]],
                       device const float2* ests [[buffer(18)]], uint tid [[thread_position_in_grid]]) {
    device WvLayer& l = h.l[r];
    if (tid >= wv_n(l.asked, h.lmax)) return;
    uint id = asked[r * h.lmax + tid];
    // (if the layer is gone through once more: what was asked before)
    device WvNode& q = nodes[id];
    const int ia = atomic_load_explicit(&asks[id].a, memory_order_relaxed), ib = atomic_load_explicit(&asks[id].b, memory_order_relaxed);
    float a = ia == INT_MAX ? q.a : ia / 65536.0f, b = ia == INT_MAX ? q.b : ib / 65536.0f;
    atomic_store_explicit(&asks[id].a, INT_MAX, memory_order_relaxed);
    atomic_store_explicit(&asks[id].b, INT_MIN, memory_order_relaxed);
    float2 v = bounds[id];
    float eps = wv_eps(h, r);
    q.a = a;
    q.b = b;
    if (v.y - v.x <= eps || v.x >= b - eps || v.y <= a + eps) return;
    if (q.base != NONE && q.opened == 0) return;     // (`wave_veil` has asked for it without the shots)
    if (q.nt[0] == 0 || q.nt[1] == 0) return;        // (a list of its turns is not there yet)
    if (q.made == 0) {
        if (!wv_new_guess(h, q, id)) return;
        for (int z = 0; z < 2; z++) {
            q.n[z] = 1;
            q.fresh[z] = 1;
            wv_g(q).on[z][0] = 0;
            wv_g(q).used[z][0] = 0;
            for (int i = 0; i < WG; i++) {
                wv_g(q).mix[z][i] = 0;
                wv_g(q).strip[z][i] = NONE;
            }
            q.nx[z] = q.xcap[z] = q.ccap[z] = q.xdone[z] = 0;
            q.full[z] = 0;
        }
        // (with something in the air: what does without it first)
        if (q.base != NONE && nodes[q.base].made != 0 && (h.veils & 64) != 0) {
            device const WvNode& o = nodes[q.base];
            device const WvState& s = states[id];
            device const WvState& t = states[q.base];
            bool same = s.x == t.x;
            for (int i = 0; i < 2; i++) same = same && s.f[i].px == t.f[i].px && s.f[i].py == t.f[i].py;
            for (int z = 0; z < 2 && same; z++) {
                if (q.list[z] != o.list[z] || q.nt[z] != o.nt[z]) continue;
                uint n = 0;
                for (uint i = 0; i < o.n[z] && n < 8; i++) {
                    if (wv_g(o).mix[z][i] > 0) wv_g(q).on[z][n++] = wv_g(o).on[z][i];
                }
                if (n == 0) continue;
                q.n[z] = n;
                q.fresh[z] = (1u << n) - 1;
                for (uint i = 0; i < n; i++) wv_g(q).used[z][i] = 0;
            }
        }
        q.hope[0] = 1000;
        q.hope[1] = -1000;
        q.now = 0;
        q.firm[0] = q.firm[1] = 0;
    }
    q.now += 1;
    // It is to be proven that it is worth `b` at least, or `a` at most: by the side that hopes for it, if both do by the one whose
    // guess has come to as much before, or the one that was thought to when it was asked for. If
    // neither has a guess that could do it, both look for a better one.
    const bool ours = min(q.hope[0], v.y) >= b - eps, theirs = max(q.hope[1], v.x) <= a + eps;
    const float2 e = ests[id];
    const float aim = clamp(asks[id].aim, v.x, v.y);
    // (what is proven but for the last bit needs no more work)
    const bool up = v.y <= a + 2 * eps ? true : v.x >= b - 2 * eps ? false : !untried(e.x) && e.x >= b - eps ? true : !untried(e.y) && e.y <= a + eps ? false : 2 * aim >= a + b;
    q.made = 1 | (ours == theirs ? (ours ? (up ? 2 : 4) : 6) : ours ? 2 : 4);
    const uint i = wv_add(l.act, 1), at = l.act_from + i;
    if (at >= h.lmax) return;
    act[at] = id;
    atomic_fetch_add_explicit((device atomic_uint*)&h.opens[0], 1, memory_order_relaxed);
}
// Its strips and the cells to be played, a group for a position: a fresh turn against all that aims no shot; and those of the mix against
// the shots that need it.
kernel void wave_open(constant uint& r [[buffer(25)]], device WvHead& h [[buffer(26)]], device WvNode* nodes [[buffer(6)]], device WvStrip* strips [[buffer(11)]],
                      device WvCell* cells [[buffer(12)]], device const uint* act [[buffer(17)]], device WvTodo* todo [[buffer(20)]], device const uint* turns [[buffer(13)]],
                      device uint* extras [[buffer(29)]], uint tid [[threadgroup_position_in_grid]], uint lane [[thread_index_in_simdgroup]]) {
    threadgroup uchar cols[32];
    device WvLayer& l = h.l[r];
    if (tid >= h.opens[0]) return;
    const uint id = act[l.act_from + tid];
    device WvNode& q = nodes[id];
    const uint made = q.made;
    for (int z = 0; z < 2; z++) {
        if (!((made >> (1 + z)) & 1)) continue;
        const int y = 1 - z, guess = q.n[z];
        const uint few = q.few[y], nx = q.nx[y], done = q.xdone[y], cap = q.xcap[y], f = simd_broadcast_first(q.fresh[z]);
        const bool grows = simd_any(cap != q.ccap[z]);
        device const uint* list = turns + q.list[y];
        device uint* ex = extras + q.xat[y];
        uint own[WG], news = 0, needs[WX / 32 + 1], used = 0;
        for (int i = 0; i < guess; i++) {
            own[i] = simd_broadcast_first(wv_g(q).strip[z][i]);
            news += own[i] == NONE;
            used |= wv_g(q).mix[z][i] != 0 ? 1u << i : 0;
        }
        bool any_need = false;
        for (uint k = lane; k < nx; k += 32) {
            needs[k / 32] = ex[k] & XNEED;
            any_need = any_need || needs[k / 32] != 0;
        }
        any_need = simd_any(any_need);
        // (which of those it needs are not there)
        uint n = 0;
        for (uint m = any_need ? used : 0; m != 0; m &= m - 1) {
            const int i = ctz(m);
            const bool fresh = (f >> i) & 1;
            const uint from = fresh ? 0 : strips[own[i]].at + few;
            for (uint k = lane; k < nx; k += 32) {
                if (needs[k / 32] != 0) n += fresh || k >= done || cells[from + k].child == LATER ? 1 : 0;
            }
        }
        n = popcount(f) * few + simd_sum(n);
        const uint blocks = grows ? (uint)guess : news, size = few + cap;
        uint3 got = 0;
        bool full = false;
        if (lane == 0) {
            got.x = news == 0 ? 0 : atomic_fetch_add_explicit(&h.strips, news, memory_order_relaxed);
            got.y = l.from + (n == 0 ? 0 : wv_add(l.cells, n));
            got.z = blocks == 0 ? 0 : atomic_fetch_add_explicit(&h.cused, blocks * size, memory_order_relaxed);
            full = got.x + news > h.smax || got.z + blocks * size > h.cmax || got.y + n > h.tmax;
            if (full) atomic_fetch_or_explicit(&h.full, got.x + news > h.smax ? 1 : 2, memory_order_relaxed);
        }
        if (simd_any(full)) return;
        got = simd_broadcast_first(got);
        uint s = got.x, to = got.y, at = got.z;
        // (what stands for a shot: its body with the gun used)
        cols[lane] = 0;
        simdgroup_barrier(mem_flags::mem_threadgroup);
        for (uint k = lane; k < few; k += 32) {
            if (((list[k] >> 5) & 7) == 4) cols[list[k] & 31] = k;
        }
        simdgroup_barrier(mem_flags::mem_threadgroup);
        for (int i = 0; i < guess; i++) {
            const bool fresh = (f >> i) & 1;
            uint first;
            if (own[i] == NONE || grows) {
                if (own[i] == NONE) {
                    own[i] = s++;
                    if (lane == 0) wv_g(q).strip[z][i] = own[i];
                } else if (!fresh) {
                    const uint was = simd_broadcast_first(strips[own[i]].at);
                    for (uint k = lane; k < few + done; k += 32) cells[at + k] = cells[was + k];
                }
                if (lane == 0) strips[own[i]].at = at;
                first = at;
                at += size;
            } else {
                first = simd_broadcast_first(strips[own[i]].at);
            }
            simdgroup_barrier(mem_flags::mem_device);
            if (fresh) {
                if (lane == 0) strips[own[i]] = WvStrip{id, (uint)wv_g(q).on[z][i] | (uint)z << 31, first, 0};
                for (uint k = lane; k < few; k += 32) {
                    cells[first + k] = WvCell{BAD, 0, (ushort)k, 0, 0};
                    todo[to + k] = WvTodo{first + k, own[i]};
                }
                to += few;
            }
            const uint begin = fresh ? 0 : done;
            for (uint k = begin + lane; k < nx; k += 32) {
                const uint shot = ex[k] & XSHOT;
                cells[first + few + k] = WvCell{LATER, 0, (ushort)shot, few + k - cols[list[shot] & 31], 0};
            }
            if (!any_need || !((used >> i) & 1)) continue;
            simdgroup_barrier(mem_flags::mem_device);
            for (uint m = 0; m < nx; m += 32) {
                const uint k = m + lane, c = first + few + k;
                const uint is = k < nx && needs[k / 32] != 0 && cells[c].child == LATER ? 1 : 0;
                const uint put = to + simd_prefix_exclusive_sum(is);
                if (is) {
                    cells[c] = WvCell{BAD, 0, (ushort)(ex[k] & XSHOT), 0, 0};
                    todo[put] = WvTodo{c, own[i]};
                }
                to += simd_sum(is);
            }
        }
        for (uint k = lane; k < nx && any_need; k += 32) ex[k] &= ~XNEED;
        if (lane == 0) {
            q.fresh[z] = 0;
            q.xdone[y] = nx;
            q.ccap[z] = cap;
        }
        simdgroup_barrier(mem_flags::mem_device);
    }
}

// Can fighter `i` hit with power on the tick `t` from here (1: the next one)? `dash`: the ticks until it can dash, `push`: until the
// other can push it
inline bool may_power(thread const Ctx& c, int i, int t, int dash, int push) {
    if (c.s.f[i].power_until != NO_BUFF) return true;
    const int far = t + 1 + (dash < t ? 3 : 0) + (push < t ? 3 : 0);
    for (int k = 0; k < c.R->n_pads; k++) {
        if (c.R->pad_kind[k] == 0 || !(c.s.pad_avail[k] || c.s.pad_respawn[k] - c.s.tick < t)) continue;
        if (cheb(c.R->pad_x[k], c.R->pad_y[k], c.s.f[i].px, c.s.f[i].py) <= far) return true;
    }
    return false;
}

// Can it have power in one of the next `d` ticks: has it, or is a pad where it can come to? (A key says nothing of that where its shots can not
// hit; but one that is in the air already is not in the key of the position without it, or is not there yet.)
inline bool gets_power(thread const Ctx& c, int2 at, int step, int dash, int push, int d, uint pads, thread const int* wait) {
    int far = step >= d ? 0 : 1 + (d - 1 - step) / imax_(c.R->move_cooldown, 1);
    if (dash < d) far += c.R->dash_distance;
    if (c.win->w->burst_at >= 0 && push < d) far += c.R->atk_push[c.win->w->burst_at];
    for (int k = 0; k < c.R->n_pads; k++) {
        if (c.R->pad_kind[k] == 0 || !((pads >> k & 1) != 0 || wait[k] < d)) continue;
        if (cheb(c.R->pad_x[k], c.R->pad_y[k], at.x, at.y) <= far) return true;
    }
    return false;
}
inline bool gets_power(thread const Ctx& c, int i, int d) {
    thread const GFighter& f = c.s.f[i];
    if (f.power_until != NO_BUFF) return true;
    uint pads = 0;
    int wait[NPADS];
    for (int k = 0; k < NPADS; k++) {
        pads |= (uint)(c.s.pad_avail[k] != 0) << k;
        wait[k] = c.s.pad_respawn[k] - c.s.tick;
    }
    return gets_power(c, int2(f.px, f.py), f.cd_move, f.cd_dash, c.s.f[1 - i].cd_attack[imax_(c.win->w->burst_at, 0)], d, pads, wait);
}
inline bool gets_power(thread const Ctx& c, device const WvState& s, int i, int d) {
    device const WvF& f = s.f[i];
    if (f.power != -32768) return true;
    int wait[NPADS];
    for (int k = 0; k < NPADS; k++) wait[k] = s.respawn[k] - s.tick;
    return gets_power(c, int2(f.px, f.py), f.step, f.dash, s.f[1 - i].cd[imax_(c.win->w->burst_at, 0)], d, s.pads, wait);
}

// ---- the cells: a tick is played, and the position it leads to looked up
// Is there anything in the air: shots, and (`h.veils`) frost?
inline bool wv_air(int shots, int areas, device const WvHead& h) { return shots != 0 || (areas != 0 && (h.veils & 32) != 0); }
// The key of a position without what is in the air. (It has none after.) False: nothing can happen then, or the port cannot tell.
inline bool wv_bare(thread Ctx& c, thread const Win& W, int x, int d, thread ulong& a, thread ulong& b, thread int& pic, device const WvHead& h) {
    c.s.n_proj = 0;
    if ((h.veils & 32) != 0) c.s.n_areas = 0;
    WLook k;
    look(c, W, d, k);
    const Hsh key = win_key(c, W, x, k, pic);
    a = key.a;
    b = key.b;
    return c.flags == 0 && !c.quiet;
}
kernel void wave_play(WV_WORLD, device const WvState* states [[buffer(4)]], device const ulong2* keys [[buffer(9)]],
                      device const uint* table [[buffer(10)]], device const WvStrip* strips [[buffer(11)]], device WvCell* cells [[buffer(12)]],
                      device const uint* turns [[buffer(13)]], device const WvNode* nodes [[buffer(6)]], device WvMiss* misses [[buffer(14)]],
                      device const WvTodo* todo [[buffer(20)]], uint tid [[thread_position_in_grid]]) {
    device WvLayer& l = h.l[r];
    if (tid >= h.now_n) return;
    const uint cell = todo[h.now_from + tid].cell, strip = todo[h.now_from + tid].strip;
    WvCell o = cells[cell];
    WvStrip of = strips[strip];
    device const WvState& s = states[of.node];
    uint world = s.world, x = s.x;
    WV_CTX(c, W, world)
    int gain;
    uint2 two = wv_pair(nodes[of.node], turns, of.turn, o.turn);
    o.child = NONE;
    bool fine = wv_tick(c, W, s, two.x, two.y, gain);
    o.gain = (short)gain;
    o.where = o.moved = 0;
    for (int z = 0; z < 2; z++) {
        int i = z == 0 ? x : 1 - x;
        uint t = z == 0 ? two.x : two.y, kind = (t >> 5) & 7;
        o.where |= ((uint)(c.s.f[i].px - s.f[i].px + 8) & 15) << (8 * z) | ((uint)(c.s.f[i].py - s.f[i].py + 8) & 15) << (8 * z + 4);
        if (fine) o.moved |= ((uint)(c.moved_to[i].x - s.f[i].px + 8) & 15) << (8 * z) | ((uint)(c.moved_to[i].y - s.f[i].py + 8) & 15) << (8 * z + 4);
        if ((t & 31) >= 9) o.where |= 1u << (20 + z);
        if (s.f[i].power != -32768 || c.s.f[i].power_until != NO_BUFF) o.where |= 1u << (22 + z);
        o.where |= (kind == 1 ? 1u : kind == 4 ? 2u : 0u) << (28 + 2 * z);
    }
    bool known = false;
    if (fine && !c.s.res_set) {
        int d = (int)r - 1;
        WLook k;
        look(c, W, d, k);
        int even = 0;
        uint rest[2];
        if (settled(c, W, x, k, even, rest)) {
            o.gain = (short)(gain + even);
            o.where |= 1u << 24;
        } else if (c.flags == 0) {
            int pic;
            Hsh key = win_key(c, W, x, k, pic);
            o.where |= (uint)pic << 16 | (c.quiet ? 1u << 25 : 0u);
            known = true;
            if (c.flags == 0 && !c.quiet) {
                uint at = wv_slot(key.a);
                o.child = WAITS;
                while (true) {
                    uint v = table[at & h.mask];
                    if (v == 0) break;
                    if ((v & KIN) == 0 && keys[v - 1].x == key.a && keys[v - 1].y == key.b) {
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
    // (what a hit more takes: a shot with power; and what may come without it, as in `wave_born`)
    const int hit = W.w->gun_at < 0 ? 0 : powered(c, hit_damage(c.R->atk_damage[W.w->gun_at], c.R->armor)), slam = 2 * powered(c, c.R->fighter_collision_damage);
    for (int z = 0; z < 2; z++) {
        if (c.s.f[z == 0 ? x : 1 - x].hp <= hit + slam + (known ? c.loss[z] : 60)) o.where |= 1u << (26 + z);
        if (!known || (c.heal[z] > 0 && c.s.f[z == 0 ? x : 1 - x].hp + W.w->heal * c.heal[z] > c.R->max_hp)) o.moved |= 1u << (18 + z);
        if (fine && (o.child == NONE ? may_power(c, z == 0 ? x : 1 - x, (int)r, 0, 0) : gets_power(c, z == 0 ? x : 1 - x, (int)r - 1))) o.moved |= 1u << (16 + z);
    }
    if (c.flags != 0) {
        atomic_fetch_add_explicit(&h.bad, 1, memory_order_relaxed);
        o = WvCell{BAD, 0, o.turn, 0, 0};
    }
    cells[cell] = o;
    if (r <= 2 || o.child != strip || h.veils == 0 || !wv_air(c.s.n_proj, c.s.n_areas, h)) return;
    // A new position with shots in the air: the same one without them has to be there too.
    ulong a, b;
    int pic;
    if (!wv_bare(c, W, x, (int)r - 1, a, b, pic, h)) return;
    for (uint at = wv_slot(a);; at++) {
        const uint v = table[at & h.mask];
        if (v == 0) break;
        if ((v & KIN) == 0 && keys[v - 1].x == a && keys[v - 1].y == b) return;
    }
    const uint m = wv_add(l.miss, 1);
    misses[m] = WvMiss{{a, b}, cell | BARE, m, 0, 0};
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
        } else if ((v & KIN) == 0 && keys[v - 1].x == a && keys[v - 1].y == b) {
            m.rep = tid;
            m.node = v - 1;
            return;
        }
        at++;
    }
}

#endif
