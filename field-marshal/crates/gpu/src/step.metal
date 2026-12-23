// One tick of the Victris engine (0.24.0) on the GPU, for every pair of turns a solver asks
// about. A line-by-line port of crates/engine/src/step.rs (phases 1 to 8, no event list), plus
// the solver's fingerprint of the state after the tick (grow3's `parts`) and the change in the
// hp lead. Integer math only, so the result is the same as the Rust engine's to the bit; the
// host proves it (gpucheck) by comparing both on millions of positions.
//
// What this port does not hold (more shots or frosts than its arrays, a sweep longer than its
// buffer, a sight line outside the table) is never guessed: the pair is flagged and the host
// plays it on the CPU instead.

#include <metal_stdlib>
using namespace metal;

#define GP 16  // shots in the air this port holds (the engine: 16)
#ifndef STOP
#define STOP 0
#endif
#ifndef TP
#define TP GP  // shots a play has room for, those it only knows the tiles of aside
#endif
#define GA 4   // frost areas (the engine: 6)
#define NPADS 8
#define NATK 4

constant int NO_BUFF = (-2147483647 - 1);
constant long SUB = 1000;
constant int UNLIMITED = 1000000000;
constant int LOSR = 8;
constant int LOSS = 17;

// fighter states, in the engine's order
constant int IDLE = 0;
constant int DASHING = 1;
constant int RECOVERING = 2;
constant int STUNNED = 3;
constant int DEAD = 4;

// attack kinds
constant int K_PROJ = 0;
constant int K_AREA = 1;
constant int K_BURST = 2;

// flags: why a pair must be played on the CPU instead
constant uint F_PROJ = 1;
constant uint F_AREA = 2;
constant uint F_RAY = 4;
constant uint F_INPUT = 8;
constant uint F_TURN = 16;
constant uint F_SIGHT = 32;
constant uint F_CLAIM = 64;
constant int SUBI = 1000;

constant int DXS[8] = {0, 1, 1, 1, 0, -1, -1, -1};
constant int DYS[8] = {-1, -1, 0, 1, 1, 1, 0, -1};

struct GFighter {
    int px, py, hp, state, state_end, cd_move, cd_dash, cd_shout;
    int cd_attack[NATK];
    int ticks_outside, invulnerable, alive, damage_dealt, power_until;
};

struct GProj {
    uint id;
    int owner, attack, ox, oy, tx, ty, traveled, max_travel, px, py, ex, ey, speed, damage, bounces_left;
};

struct GArea {
    uint id;
    int owner, attack, px, py, ox, oy, launched, explodes, radius, damage, slow;
};

struct GState {
    long seed;
    ulong rng;
    int tick, n_proj, n_areas;
    uint next_id;
    int zone_radius, res_set, res_winner, res_reason;
    int res_final, pad0;
    GFighter f[2];
    GProj p[GP];
    GArea a[GA];
    int pad_avail[NPADS];
    int pad_respawn[NPADS];
};

// The same as a play holds it.
struct TState {
    long seed;
    ulong rng;
    int tick, n_proj, n_areas;
    uint next_id;
    int zone_radius, res_set, res_winner, res_reason;
    int res_final, pad0;
    // (each somewhere of its own: one array inside of here that is asked for by a number only
    // known as it runs, and nothing of a play could stay in registers)
    thread GFighter* f;
    thread GProj* p;
    thread GArea* a;
    thread int* pad_avail;
    thread int* pad_respawn;
};

inline void give(device GState& to, thread const TState& s) {
    to.seed = s.seed;
    to.rng = s.rng;
    to.tick = s.tick;
    to.n_proj = s.n_proj;
    to.n_areas = s.n_areas;
    to.next_id = s.next_id;
    to.zone_radius = s.zone_radius;
    to.res_set = s.res_set;
    to.res_winner = s.res_winner;
    to.res_reason = s.res_reason;
    to.res_final = s.res_final;
    to.pad0 = s.pad0;
    to.f[0] = s.f[0];
    to.f[1] = s.f[1];
    for (int j = 0; j < TP; j++) to.p[j] = s.p[j];
    for (int j = 0; j < GA; j++) to.a[j] = s.a[j];
    for (int j = 0; j < NPADS; j++) {
        to.pad_avail[j] = s.pad_avail[j];
        to.pad_respawn[j] = s.pad_respawn[j];
    }
}

struct GRules {
    int max_ticks, max_hp, move_cooldown, sight_radius, armor, n_attacks;
    int atk_kind[NATK], atk_damage[NATK], atk_cooldown[NATK], atk_range[NATK], atk_speed[NATK];
    int atk_bounces[NATK], atk_fuse[NATK], atk_radius[NATK], atk_slow[NATK], atk_push[NATK];
    int dash_distance, dash_cooldown, dash_recovery, wall_slam_damage, wall_slam_stun, fighter_collision_damage;
    int z_start, z_interval, z_step, z_min, z_dbase, z_dstep, z_dstep_ticks;
    int pickups_on, has_health, health_amount, health_respawn, has_power, power_duration, power_num, power_den, power_respawn;
    int legacy_pickups;
    int w, h, cx, cy, n_pads;
    int pad_x[NPADS], pad_y[NPADS], pad_kind[NPADS];
    int walls_off, los_off, gun, hits;   // (hits: how many shots a side can have fired by the end of the longest solve)
    int kill;   // what a kill is worth on top of the hp it takes, and dying costs (`window::KILL`)
    int sweep_off[NATK];
};

struct GReq {
    uint pos;
    uint t0;
    uint t1;
    // bits 0-7: ticks still to solve after this one (the fingerprint's r); bit 8: our seat;
    // bits 9-15: which map and rules (world)
    uint meta;
};

struct GOut {
    ulong k_hi;
    ulong k_lo;
    int g;
    uint flags;
    short c[16];
};

struct GSum {
    int hp_lost[2];
    int slam[2];
};

// The first tick of a new shot's flight from (0, 0) in one direction (per world and shot
// attack, worked out by the host with the engine's own ray code): the tiles it sweeps, in
// order, each with where the shot enters it (rounded up), and where it ends if nothing stops it.
#define SWD 72
#define SWS (2 * SWD + 1)
#define SWT 8
struct GSweep {
    int n;      // tiles, or -1: more than this table holds
    int sb;     // travel at the end of the tick
    int ex, ey; // end point (sub-tile units) from the origin
    int etx, ety;
    int range;  // the shot has gone its range at the end of the tick
    char tx[SWT];
    char ty[SWT];
    int ceil_e[SWT];
};

// A shot already in the air at the start of the tick (per position, worked out by the host):
// the open tiles it sweeps before any wall, in order (a fighter on one stops it there), and
// what it is after the tick if none does.
struct GFlight {
    int n_open;  // or -1: more than this holds
    int kept;    // 1: still flying (or turned off a wall) after the tick, 0: ended on a wall or at its range
    short tx[SWT];
    short ty[SWT];
    GProj after;
};

static_assert(sizeof(GFighter) == 68, "GFighter");
static_assert(sizeof(GProj) == 64, "GProj");
static_assert(sizeof(GArea) == 48, "GArea");
static_assert(sizeof(GState) == 56 + 136 + 64 * GP + 48 * GA + 64, "GState");
static_assert(sizeof(GOut) == 56, "GOut");
static_assert(sizeof(GSweep) == 28 + 2 * SWT + 4 * SWT, "GSweep");
static_assert(sizeof(GFlight) == 8 + 4 * SWT + 64, "GFlight");

// A shot in the air as plays need it when nothing of it is kept but where it can hit: worked out
// once for a position (`ways_make`), not for every pair of turns.
struct GWay {
    char n;        // tiles it crosses in this tick (-1: not known)
    char kept;     // it flies on after it
    char owner;
    char m;        // tiles it crosses in the next
    short damage, pad;
    char on[14], then[14];
};
static_assert(sizeof(GWay) == 36, "GWay");

struct Turn {
    int mv;    // -1 none, -2 bad, 0..7 a direction
    int dash;
    int akind; // 0 none, 1 unknown, 2 named with no target, 3 named with a bad target, 4 named at a tile
    int aid;
    int tx, ty;
};

struct Valid {
    int mv, dash, atk, tx, ty;
};

struct Win;
struct Ctx {
    constant GRules* R;
    device const GSweep* sweeps;
    device const GFlight* flights;
    device const uchar* walls;
    device const uchar* blocked;
    device const uchar* los;
    TState s;
    thread int* hp_lost;
    thread int* slam;
    thread int* took;   // packs each took by itself, and pushed onto one; what it had lost when it was; power, by itself
    uint flags;
    int n_in;
    // shots in the air as `GWay`s, and not in `s`: how many, and which still fly after the tick
    device const GWay* ways;
    int n_ways = 0;
    uint air = 0;
    // the shot fighter `who` fires (-1: nobody's is asked for): what it is fired with (-1: it
    // was not), where it flies from, where it was aimed from, whether nothing can hit the other,
    // and what became of it: 1 it flies on (as `put` of those in the air), 2 it hit, 0 neither
    int who, shot, from[2], aim[2], safe, went, put;
#ifdef WAVE
    // the lines of shots; and what `print` found: the most each can lose in the ticks it is for (ours first),
    // the pads that heal it, whether nothing at all can happen
    thread const Win* win;
    int loss[2], heal[2];
    bool quiet;
    uint idle;         // sides whose timers and place the last key says nothing of (bits 0, 1), or not whether the other has power (bits 2, 3)
    int2 moved_to[2];   // where both are when they have moved: aims are judged from there, before anything is pushed
#endif
};

// A context with room for a state.
#define CTX(c) \
    GFighter c##_f[2]; \
    GProj c##_p[TP]; \
    GArea c##_a[GA]; \
    int c##_pads[2][NPADS], c##_lost[2], c##_slam[2], c##_took[8]; \
    Ctx c; \
    c.s.f = c##_f; \
    c.s.p = c##_p; \
    c.s.a = c##_a; \
    c.s.pad_avail = c##_pads[0]; \
    c.s.pad_respawn = c##_pads[1]; \
    c.hp_lost = c##_lost; \
    c.slam = c##_slam; \
    c.took = c##_took;

// ---------------------------------------------------------------- integer helpers

inline long labs_(long a) { return a < 0 ? -a : a; }
inline int iabs_(int a) { return a < 0 ? -a : a; }
inline long lmin_(long a, long b) { return a < b ? a : b; }
inline long lmax_(long a, long b) { return a > b ? a : b; }
inline int imin_(int a, int b) { return a < b ? a : b; }
inline int imax_(int a, int b) { return a > b ? a : b; }
inline long lsign_(long a) { return a > 0 ? 1 : (a < 0 ? -1 : 0); }

// Rust's div_euclid / rem_euclid for b > 0 (the only case used)
inline long ldiv_e(long a, long b) {
    long q = a / b;
    if (a % b < 0) q -= 1;
    return q;
}
inline long lrem_e(long a, long b) {
    long r = a % b;
    if (r < 0) r += b;
    return r;
}
inline int idiv_e(int a, int b) {
    int q = a / b;
    if (a % b < 0) q -= 1;
    return q;
}

inline int cheb(int ax, int ay, int bx, int by) { return imax_(iabs_(ax - bx), iabs_(ay - by)); }

// ---------------------------------------------------------------- map

inline bool in_bounds(thread const Ctx& c, int x, int y) { return x >= 0 && y >= 0 && x < c.R->w && y < c.R->h; }

inline bool is_wall(thread const Ctx& c, int x, int y) {
    return !in_bounds(c, x, y) || c.walls[c.R->walls_off + y * c.R->w + x] != 0;
}

inline bool step_blocked(thread const Ctx& c, int x, int y, int dir) {
    if (in_bounds(c, x, y)) {
        return (c.blocked[c.R->walls_off + y * c.R->w + x] >> dir) & 1;
    }
    int dx = DXS[dir], dy = DYS[dir];
    if (is_wall(c, x + dx, y + dy)) return true;
    return dx != 0 && dy != 0 && (is_wall(c, x + dx, y) || is_wall(c, x, y + dy));
}

inline bool has_los(thread Ctx& c, int ax, int ay, int bx, int by) {
    if (ax == bx && ay == by) return true;
    if (in_bounds(c, ax, ay) && in_bounds(c, bx, by) && cheb(ax, ay, bx, by) <= LOSR) {
        int i = c.R->los_off + (ay * c.R->w + ax) * LOSS * LOSS + (by - ay + LOSR) * LOSS + (bx - ax + LOSR);
        return c.los[i] != 0;
    }
    // never asked by the shipped rules (sight 8, frost radius 1): the CPU traces it
    c.flags |= F_SIGHT;
    return false;
}

inline bool in_blast(thread Ctx& c, int px, int py, int radius, int x, int y) {
    return cheb(px, py, x, y) <= radius && !is_wall(c, x, y) && has_los(c, px, py, x, y);
}

// ---------------------------------------------------------------- step.rs

inline Turn decode(thread Ctx& c, uint code) {
    Turn t;
    uint m = code & 15;
    t.mv = m == 0 ? -1 : (m == 1 ? -2 : (int)m - 2);
    uint d = (code >> 4) & 15;
    t.dash = d == 0 ? -1 : (d == 1 ? -2 : (int)d - 2);
    uint a = code >> 8;
    t.aid = (int)((a >> 3) & 7);
    uint k = a & 7;
    t.akind = k >= 4 ? 4 : (int)k;
    t.tx = (int)((a >> 6) & 255) - 64;
    t.ty = (int)((a >> 14) & 255) - 64;
    if (t.mv > 7 || t.dash > 7 || (t.akind >= 2 && t.aid >= c.R->n_attacks)) {
        c.flags |= F_TURN;
    }
    return t;
}

inline int hit_damage(int base, int armor) { return imax_(base - armor, 1); }

inline Valid validate(thread Ctx& c, int i, Turn t) {
    Valid v = {-1, -1, -1, 0, 0};
    thread GFighter& f = c.s.f[i];
    bool has_move = t.mv != -1;
    bool has_dash = t.dash != -1;
    bool has_attack = t.akind != 0;
    if (!has_move && !has_dash && !has_attack) return v;
    if (f.state != IDLE) return v;
    if (!(has_move && has_dash)) {
        if (t.mv >= 0 && t.mv < 8) {
            if (f.cd_move > 0) {
            } else if (step_blocked(c, f.px, f.py, t.mv)) {
            } else {
                v.mv = t.mv;
            }
        }
        if (t.dash >= 0 && t.dash < 8) {
            if (f.cd_dash <= 0) v.dash = t.dash;
        }
    }
    if (t.akind >= 2 && t.aid < c.R->n_attacks) {
        if (f.cd_attack[t.aid] > 0) {
        } else if (c.R->atk_kind[t.aid] == K_BURST) {
            v.atk = t.aid;
            v.tx = 0;
            v.ty = 0;
        } else if (t.akind == 4) {
            v.atk = t.aid;
            v.tx = t.tx;
            v.ty = t.ty;
        }
    }
    return v;
}

// Simultaneous one-tile moves: who actually moves. `has` says who wants to.
inline void resolve_simultaneous(bool has0, int t0x, int t0y, bool has1, int t1x, int t1y, int p0x, int p0y, int p1x, int p1y, thread bool* ok) {
    bool has[2] = {has0, has1};
    int tx[2] = {t0x, t1x};
    int ty[2] = {t0y, t1y};
    int px[2] = {p0x, p1x};
    int py[2] = {p0y, p1y};
    ok[0] = has0;
    ok[1] = has1;
    bool contested[2] = {false, false};
    if (has0 && has1 && t0x == t1x && t0y == t1y) {
        contested[0] = true;
        contested[1] = true;
    }
    for (int i = 0; i < 2; i++) {
        if (!has[i]) continue;
        int o = (px[1] == tx[i] && py[1] == ty[i]) ? 1 : ((px[0] == tx[i] && py[0] == ty[i]) ? 0 : -1);
        if (o >= 0 && has[o] && tx[o] == px[i] && ty[o] == py[i]) contested[i] = true;
    }
    for (int i = 0; i < 2; i++) {
        if (contested[i]) ok[i] = false;
    }
    bool changed = true;
    while (changed) {
        changed = false;
        for (int i = 0; i < 2; i++) {
            if (!ok[i]) continue;
            int o = (px[1] == tx[i] && py[1] == ty[i]) ? 1 : ((px[0] == tx[i] && py[0] == ty[i]) ? 0 : -1);
            if (o >= 0 && o != i && !ok[o]) {
                ok[i] = false;
                changed = true;
            }
        }
    }
}

inline int damage(thread Ctx& c, int target, int amount, int attacker) {
    if (attacker >= 0) {
        if (attacker == target) return 0;
        if (c.R->pickups_on && c.R->has_power && c.s.f[attacker].power_until != NO_BUFF) {
            amount = amount * c.R->power_num / c.R->power_den;  // (small, and never below 0)
        }
    }
    int dealt = imin_(c.s.f[target].hp, amount);
    c.s.f[target].hp -= dealt;
    c.hp_lost[target] += dealt;
    if (attacker >= 0) c.s.f[attacker].damage_dealt += dealt;
    return dealt;
}

inline int slow_penalty(thread Ctx& c, int i, int tick) {
    int penalty = 0;
    int x = c.s.f[i].px, y = c.s.f[i].py;
    for (int j = 0; j < c.s.n_areas; j++) {
        GArea b = c.s.a[j];
        if (b.slow <= penalty || tick <= b.launched || tick > b.explodes) continue;
        if (b.owner == i || !in_blast(c, b.px, b.py, b.radius, x, y)) continue;
        penalty = b.slow;
    }
    return penalty;
}

// true when the aimed attack can't be fired at the target from (x, y)
inline bool target_problem(thread Ctx& c, int x, int y, int ai, int tx, int ty) {
    if (tx == x && ty == y) return true;
    if (c.R->atk_kind[ai] == K_AREA) {
        if (cheb(x, y, tx, ty) > c.R->atk_range[ai]) return true;
        if (is_wall(c, tx, ty)) return true;
        if (!(cheb(x, y, tx, ty) <= c.R->sight_radius && has_los(c, x, y, tx, ty))) return true;
    }
    return false;
}

inline void grant_power(thread Ctx& c, int i, int until) {
    int cur = c.s.f[i].power_until == NO_BUFF ? -1 : c.s.f[i].power_until;
    c.s.f[i].power_until = imax_(cur, until);
}

// Fighter i takes pad pi. A deferred power buff goes to (later_i, later_until).
inline void take_pad(thread Ctx& c, int pi, int i, int tick, bool defer, thread int* later_i, thread int* later_until, thread int& n_later) {
    c.s.pad_avail[pi] = 0;
    if (c.R->pad_kind[pi] == 0) {
        c.s.pad_respawn[pi] = tick + c.R->health_respawn;
        c.s.f[i].hp = imin_(c.R->max_hp, c.s.f[i].hp + c.R->health_amount);
        c.took[defer ? 2 + i : i] += 1;
        if (defer) c.took[4 + i] = c.hp_lost[i];
    } else {
        c.s.pad_respawn[pi] = tick + c.R->power_respawn;
        int until = tick + c.R->power_duration - 1;
        if (defer) {
            if (n_later >= NPADS) {
                c.flags |= F_CLAIM;
                return;
            }
            later_i[n_later] = i;
            later_until[n_later] = until;
            n_later++;
        } else {
            grant_power(c, i, until);
            c.took[6 + i] += 1;
        }
    }
}

inline int stocked_pad(thread const Ctx& c, int x, int y) {
    if (!c.R->pickups_on) return -1;
    for (int pi = 0; pi < c.R->n_pads; pi++) {
        if (c.s.pad_avail[pi] && c.R->pad_x[pi] == x && c.R->pad_y[pi] == y) return pi;
    }
    return -1;
}

inline void take_pads_underfoot(thread Ctx& c, int tick) {
    if (!c.R->pickups_on) return;
    int li[1], lu[1];
    int nl = 0;
    for (int pi = 0; pi < c.R->n_pads; pi++) {
        if (!c.s.pad_avail[pi]) continue;
        int x = c.R->pad_x[pi], y = c.R->pad_y[pi];
        int i;
        if (c.s.f[0].alive && c.s.f[0].px == x && c.s.f[0].py == y) {
            i = 0;
        } else if (c.s.f[1].alive && c.s.f[1].px == x && c.s.f[1].py == y) {
            i = 1;
        } else {
            continue;
        }
        take_pad(c, pi, i, tick, false, li, lu, nl);
    }
}

inline int octant(int fx, int fy, int tx, int ty) {
    long dx = (long)(tx - fx);
    long dy = (long)(ty - fy);
    if (dx == 0 && dy == 0) return -1;
    long ax = labs_(dx), ay = labs_(dy);
    const long T_NUM = 41421356;
    const long T_DEN = 100000000;
    if (ay * T_DEN < ax * T_NUM) return dx > 0 ? 2 : 6;
    if (ax * T_DEN < ay * T_NUM) return dy > 0 ? 4 : 0;
    if (dx > 0) return dy > 0 ? 3 : 1;
    return dy > 0 ? 5 : 7;
}

inline void push(thread Ctx& c, int attacker, int t, int dir, int tiles, int tick, thread int* later_i, thread int* later_until, thread int& n_later) {
    for (int k = 0; k < tiles; k++) {
        if (step_blocked(c, c.s.f[t].px, c.s.f[t].py, dir)) {
            damage(c, t, c.R->wall_slam_damage, attacker);
            c.slam[t] = 1;
            int until = tick + c.R->wall_slam_stun;
            thread GFighter& f = c.s.f[t];
            f.state_end = f.state == IDLE ? until : imax_(f.state_end, until);
            f.state = STUNNED;
            break;
        }
        int nx = c.s.f[t].px + DXS[dir];
        int ny = c.s.f[t].py + DYS[dir];
        int o = 1 - t;
        if (c.s.f[o].alive && c.s.f[o].px == nx && c.s.f[o].py == ny) {
            int dmg = c.R->fighter_collision_damage;
            damage(c, t, dmg, attacker);
            damage(c, o, dmg, attacker);
            break;
        }
        c.s.f[t].px = nx;
        c.s.f[t].py = ny;
        if (c.s.f[t].hp > 0 && !c.R->legacy_pickups) {
            int pi = stocked_pad(c, nx, ny);
            if (pi >= 0) take_pad(c, pi, t, tick, true, later_i, later_until, n_later);
        }
    }
}

// Is fighter t a target a shot of `owner` stops on at (x, y)?
inline bool stops_on(thread const Ctx& c, int owner, int x, int y, thread int& hit) {
    for (int t = 0; t < 2; t++) {
        thread const GFighter& f = c.s.f[t];
        if (f.alive && t != owner && !f.invulnerable && f.px == x && f.py == y) {
            hit = t;
            return true;
        }
    }
    return false;
}

// One tick of flight for a shot fired this tick (traveled 0), from the sweep table. Returns
// 1 when it is still in the air afterwards (flying or turned off a wall), 0 when it ended
// (wall, range or a fighter: `hit`).
inline int fly_new(thread Ctx& c, thread GProj& p, thread int& hit) {
    int off = c.R->sweep_off[p.attack];
    int ddx = p.tx - p.ox, ddy = p.ty - p.oy;
    if (off < 0 || p.traveled != 0 || iabs_(ddx) > SWD || iabs_(ddy) > SWD) {
        c.flags |= F_RAY;
        return 0;
    }
    device const GSweep& w = c.sweeps[off + (ddy + SWD) * SWS + (ddx + SWD)];
    if (w.n < 0) {
        c.flags |= F_RAY;
        return 0;
    }
    int lx = p.px, ly = p.py;
    for (int k = 0; k < w.n; k++) {
        int tx = p.ox + (int)w.tx[k], ty = p.oy + (int)w.ty[k];
        if (is_wall(c, tx, ty)) {
            int wx = tx - lx, wy = ty - ly;
            if (p.bounces_left > 0 && iabs_(wx) + iabs_(wy) == 1) {
                int remaining = p.max_travel - w.ceil_e[k];
                if (remaining > 0) {
                    p.ox = lx;
                    p.oy = ly;
                    p.tx = lx + (wx != 0 ? -ddx : ddx);
                    p.ty = ly + (wy != 0 ? -ddy : ddy);
                    p.px = lx;
                    p.py = ly;
                    p.ex = lx * (int)SUB;
                    p.ey = ly * (int)SUB;
                    p.max_travel = remaining;
                    p.traveled = 0;
                    p.bounces_left -= 1;
                    return 1;
                }
            }
            return 0;
        }
        if (stops_on(c, p.owner, tx, ty, hit)) return 0;
        lx = tx;
        ly = ty;
    }
    p.traveled = w.sb;
    p.ex = p.ox * (int)SUB + w.ex;
    p.ey = p.oy * (int)SUB + w.ey;
    int nx = p.ox + w.etx, ny = p.oy + w.ety;
    p.px = nx;
    p.py = ny;
    return w.range ? 0 : 1;
}

#ifdef WAVE
inline int fly_on(thread Ctx& c, thread GProj& p, thread int& hit);
#endif
inline int zone_radius_at(thread const Ctx& c, int tick) {
    int cx = c.R->cx, cy = c.R->cy, w = c.R->w, h = c.R->h;
    int full = imax_(imax_(cx, w - 1 - cx), imax_(cy, h - 1 - cy));
    if (tick < c.R->z_start) return full;
    int initial = idiv_e(imax_(w, h) + 1, 2);
    int shrinks = idiv_e(tick - c.R->z_start, c.R->z_interval);
    return imin_(full, imax_(c.R->z_min, initial - c.R->z_step * shrinks));
}

inline void check_end(thread Ctx& c, int resolved) {
    bool a0 = c.s.f[0].alive != 0, a1 = c.s.f[1].alive != 0;
    c.s.res_set = 0;
    c.s.res_winner = 0;
    c.s.res_reason = 0;
    c.s.res_final = 0;
    if (a0 && !a1) {
        c.s.res_set = 1; c.s.res_winner = 1; c.s.res_reason = 0; c.s.res_final = resolved;
        return;
    }
    if (!a0 && a1) {
        c.s.res_set = 1; c.s.res_winner = 2; c.s.res_reason = 0; c.s.res_final = resolved;
        return;
    }
    if (!a0 && !a1) {
        c.s.res_set = 1; c.s.res_winner = 0; c.s.res_reason = 1; c.s.res_final = resolved;
        return;
    }
    if (resolved + 1 < c.R->max_ticks) return;
    thread const GFighter& f0 = c.s.f[0];
    thread const GFighter& f1 = c.s.f[1];
    c.s.res_set = 1;
    c.s.res_final = resolved;
    if (f0.hp != f1.hp) {
        c.s.res_winner = f0.hp > f1.hp ? 1 : 2;
        c.s.res_reason = 2;
    } else if (f0.damage_dealt != f1.damage_dealt) {
        c.s.res_winner = f0.damage_dealt > f1.damage_dealt ? 1 : 2;
        c.s.res_reason = 3;
    } else {
        c.s.res_winner = 0;
        c.s.res_reason = 4;
    }
}

inline void step(thread Ctx& c, Turn t0, Turn t1, uint mode) {
    if (c.s.res_set) {
        c.flags |= F_INPUT;
        return;
    }
    int tick = c.s.tick;

    // ------------------------------------------------------------ phase 1: validate
    Valid v[2];
    v[0] = validate(c, 0, t0);
    v[1] = validate(c, 1, t1);

    if (!c.R->legacy_pickups) take_pads_underfoot(c, tick);

    // ------------------------------------------------------------ phase 2: dashes
    if (v[0].dash >= 0 || v[1].dash >= 0) {
        int claim_pi[NPADS], claim_i[NPADS];
        int n_claims = 0;
        bool dashers[2] = {v[0].dash >= 0, v[1].dash >= 0};
        bool active[2] = {dashers[0], dashers[1]};
        for (int i = 0; i < 2; i++) {
            if (active[i]) {
                c.s.f[i].state = DASHING;
                c.s.f[i].invulnerable = 1;
                c.s.f[i].cd_dash = c.R->dash_cooldown;
            }
        }
        int k = 0;
        while (k < c.R->dash_distance && (active[0] || active[1])) {
            bool has[2] = {false, false};
            int tx[2] = {0, 0}, ty[2] = {0, 0};
            for (int i = 0; i < 2; i++) {
                if (!active[i]) continue;
                int dir = v[i].dash;
                if (step_blocked(c, c.s.f[i].px, c.s.f[i].py, dir)) {
                    active[i] = false;
                    continue;
                }
                has[i] = true;
                tx[i] = c.s.f[i].px + DXS[dir];
                ty[i] = c.s.f[i].py + DYS[dir];
            }
            bool ok[2];
            resolve_simultaneous(has[0], tx[0], ty[0], has[1], tx[1], ty[1], c.s.f[0].px, c.s.f[0].py, c.s.f[1].px, c.s.f[1].py, ok);
            for (int i = 0; i < 2; i++) {
                if (!has[i]) continue;
                if (ok[i]) {
                    c.s.f[i].px = tx[i];
                    c.s.f[i].py = ty[i];
                    int pi = stocked_pad(c, tx[i], ty[i]);
                    if (pi >= 0 && !c.R->legacy_pickups) {
                        c.s.pad_avail[pi] = 0;
                        if (n_claims >= NPADS) {
                            c.flags |= F_CLAIM;
                        } else {
                            claim_pi[n_claims] = pi;
                            claim_i[n_claims] = i;
                            n_claims++;
                        }
                    }
                } else {
                    active[i] = false;
                }
            }
            k++;
        }
        int li[1], lu[1];
        int nl = 0;
        for (int q = 0; q < n_claims; q++) {
            take_pad(c, claim_pi[q], claim_i[q], tick, false, li, lu, nl);
        }
    }

    // ------------------------------------------------------------ phase 3: movement
    {
        bool has[2] = {false, false};
        int tx[2] = {0, 0}, ty[2] = {0, 0};
        for (int i = 0; i < 2; i++) {
            if (v[i].mv >= 0) {
                int dir = v[i].mv;
                c.s.f[i].cd_move = c.R->move_cooldown + slow_penalty(c, i, tick);
                has[i] = true;
                tx[i] = c.s.f[i].px + DXS[dir];
                ty[i] = c.s.f[i].py + DYS[dir];
            }
        }
        if (has[0] || has[1]) {
            bool ok[2];
            resolve_simultaneous(has[0], tx[0], ty[0], has[1], tx[1], ty[1], c.s.f[0].px, c.s.f[0].py, c.s.f[1].px, c.s.f[1].py, ok);
            for (int i = 0; i < 2; i++) {
                if (ok[i]) {
                    c.s.f[i].px = tx[i];
                    c.s.f[i].py = ty[i];
                }
            }
        }
    }

#ifdef WAVE
    for (int i = 0; i < 2; i++) c.moved_to[i] = int2(c.s.f[i].px, c.s.f[i].py);
#endif
    // ------------------------------------------------------------ phase 4: pickups
    take_pads_underfoot(c, tick);

    // ------------------------------------------------------------ phase 5: attacks
    int fired_f[2], fired_a[2], fired_tx[2], fired_ty[2], fired_dx[2], fired_dy[2];
    int n_fired = 0;
    for (int i = 0; i < 2; i++) {
        if (v[i].atk < 0) continue;
        int ai = v[i].atk;
        int x = c.s.f[i].px, y = c.s.f[i].py;
        bool burst = c.R->atk_kind[ai] == K_BURST;
        int tx = burst ? x : v[i].tx;
        int ty = burst ? y : v[i].ty;
        if (!burst && target_problem(c, x, y, ai, tx, ty)) continue;
        c.s.f[i].cd_attack[ai] = c.R->atk_cooldown[ai];
        fired_f[n_fired] = i;
        fired_a[n_fired] = ai;
        fired_tx[n_fired] = tx;
        fired_ty[n_fired] = ty;
        fired_dx[n_fired] = tx - x;
        fired_dy[n_fired] = ty - y;
        n_fired++;
    }
    if (n_fired > 0) {
        bool hits[2] = {false, false};
        int later_i[NPADS], later_until[NPADS];
        int n_later = 0;
        for (int k = 0; k < n_fired; k++) {
            if (c.R->atk_kind[fired_a[k]] == K_BURST) {
                int fi = fired_f[k];
                thread const GFighter& t = c.s.f[1 - fi];
                hits[k] = t.alive && !t.invulnerable && cheb(c.s.f[fi].px, c.s.f[fi].py, t.px, t.py) == 1;
            }
        }
        for (int k = 0; k < n_fired; k++) {
            int ai = fired_a[k];
            if (c.R->atk_kind[ai] == K_BURST && hits[k]) {
                int fi = fired_f[k];
                int t = 1 - fi;
                damage(c, t, hit_damage(c.R->atk_damage[ai], c.R->armor), fi);
                int dir = octant(c.s.f[fi].px, c.s.f[fi].py, c.s.f[t].px, c.s.f[t].py);
                if (dir >= 0) push(c, fi, t, dir, c.R->atk_push[ai], tick, later_i, later_until, n_later);
            }
        }
        for (int q = 0; q < n_later; q++) grant_power(c, later_i[q], later_until[q]);
        for (int k = 0; k < n_fired; k++) {
            int ai = fired_a[k];
            int fi = fired_f[k];
            int x = c.s.f[fi].px, y = c.s.f[fi].py;
            int kind = c.R->atk_kind[ai];
            if (kind == K_AREA) {
                int n = c.s.n_areas;
                if (n >= GA) {
                    c.flags |= F_AREA;
                    return;
                }
                thread GArea& b = c.s.a[n];
                b.id = c.s.next_id;
                b.owner = fi;
                b.attack = ai;
                b.px = fired_tx[k];
                b.py = fired_ty[k];
                b.ox = x;
                b.oy = y;
                b.launched = tick;
                b.explodes = tick + c.R->atk_fuse[ai];
                b.radius = c.R->atk_radius[ai];
                b.damage = c.R->atk_damage[ai];
                b.slow = c.R->atk_slow[ai];
                c.s.n_areas += 1;
                c.s.next_id += 1;
            } else if (kind == K_PROJ) {
                int n = c.s.n_proj;
                if (n >= TP) {
                    c.flags |= F_PROJ;
                    return;
                }
                thread GProj& p = c.s.p[n];
                p.id = c.s.next_id;
                p.owner = fi;
                p.attack = ai;
                p.ox = x;
                p.oy = y;
                p.tx = x + fired_dx[k];
                p.ty = y + fired_dy[k];
                p.traveled = 0;
                p.max_travel = c.R->atk_range[ai] < 0 ? UNLIMITED : c.R->atk_range[ai] * (int)SUB;
                p.px = x;
                p.py = y;
                p.ex = x * (int)SUB;
                p.ey = y * (int)SUB;
                p.speed = c.R->atk_speed[ai];
                p.damage = c.R->atk_damage[ai];
                p.bounces_left = c.R->atk_bounces[ai];
                if (fi == c.who) {
                    c.shot = ai;
                    c.from[0] = x;
                    c.from[1] = y;
                    c.aim[0] = fired_tx[k] - fired_dx[k];
                    c.aim[1] = fired_ty[k] - fired_dy[k];
                    c.safe = c.s.f[1 - fi].invulnerable;
                }
                c.s.n_proj += 1;
                c.s.next_id += 1;
            }
        }
    }

    // shots in flight, in id order: those in the air at the start of the tick from the host's
    // flights, those fired this tick from the sweep table
    if ((mode & 8) != 0) c.s.n_proj = 0;
    for (int j = 0; j < c.n_ways; j++) {
        device const GWay& w = c.ways[j];
        if (w.n < 0) {
            c.flags |= F_RAY;
            return;
        }
        int hit = -1;
        bool stopped = false;
        for (int k = 0; k < w.n && !stopped; k++) stopped = stops_on(c, w.owner, w.on[2 * k], w.on[2 * k + 1], hit);
        if (stopped) {
            damage(c, hit, hit_damage(w.damage, c.R->armor), w.owner);
        } else if (w.kept) {
            c.air |= 1u << j;
        }
    }
    if (c.s.n_proj > 0) {
        int n = c.s.n_proj;
        int kept = 0;
        for (int j = 0; j < n; j++) {
            int hit = -1;
            int owner = c.s.p[j].owner;
            int dmg = c.s.p[j].damage;
#ifdef WAVE
            if (j < c.n_in) {
                GProj p = c.s.p[j];
                int still = fly_on(c, p, hit);
                if (c.flags != 0) return;
                if (still) {
                    c.s.p[kept] = p;
                    kept++;
                } else if (hit >= 0) {
                    damage(c, hit, hit_damage(dmg, c.R->armor), owner);
                }
            } else {
#else
            if (j < c.n_in) {
                device const GFlight& fl = c.flights[j];
                if (fl.n_open < 0) {
                    c.flags |= F_RAY;
                    return;
                }
                bool stopped = false;
                for (int k = 0; k < fl.n_open; k++) {
                    if (stops_on(c, owner, (int)fl.tx[k], (int)fl.ty[k], hit)) {
                        stopped = true;
                        break;
                    }
                }
                if (stopped) {
                    damage(c, hit, hit_damage(dmg, c.R->armor), owner);
                } else if (fl.kept) {
                    c.s.p[kept] = fl.after;
                    kept++;
                }
            } else {
#endif
                GProj p = c.s.p[j];
                int still = fly_new(c, p, hit);
                if (c.flags != 0) return;
                if (owner == c.who) {
                    c.went = still ? 1 : hit >= 0 ? 2 : 0;
                    c.put = kept;
                }
                if (still) {
                    c.s.p[kept] = p;
                    kept++;
                } else if (hit >= 0) {
                    damage(c, hit, hit_damage(dmg, c.R->armor), owner);
                }
            }
        }
        for (int j = kept; j < n; j++) {
            c.s.p[j] = GProj{0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0};
        }
        c.s.n_proj = kept;
    }

    if (c.s.n_areas > 0) {
        int n = c.s.n_areas;
        for (int j = 0; j < n; j++) {
            GArea b = c.s.a[j];
            if (b.explodes != tick) continue;
            for (int i = 0; i < 2; i++) {
                thread const GFighter& f = c.s.f[i];
                if (b.owner == i || f.invulnerable || !in_blast(c, b.px, b.py, b.radius, f.px, f.py)) continue;
                damage(c, i, hit_damage(b.damage, c.R->armor), b.owner);
            }
        }
        int kept = 0;
        for (int j = 0; j < n; j++) {
            if (c.s.a[j].explodes > tick) {
                c.s.a[kept] = c.s.a[j];
                kept++;
            }
        }
        for (int j = kept; j < n; j++) {
            c.s.a[j] = GArea{0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0};
        }
        c.s.n_areas = kept;
    }

    // ------------------------------------------------------------ phase 6: zone
    for (int i = 0; i < 2; i++) {
        if (cheb(c.s.f[i].px, c.s.f[i].py, c.R->cx, c.R->cy) > c.s.zone_radius) {
            int amount = c.R->z_dbase + c.R->z_dstep * idiv_e(c.s.f[i].ticks_outside, c.R->z_dstep_ticks);
            c.s.f[i].ticks_outside += 1;
            damage(c, i, amount, -1);
        } else {
            c.s.f[i].ticks_outside = 0;
        }
    }
    int radius = zone_radius_at(c, tick);
    if (radius != c.s.zone_radius) c.s.zone_radius = radius;

    // ------------------------------------------------------------ phase 7: deaths
    for (int i = 0; i < 2; i++) {
        if (c.s.f[i].hp <= 0) {
            c.s.f[i].alive = 0;
            c.s.f[i].state = DEAD;
            c.s.f[i].invulnerable = 0;
        }
    }

    // ------------------------------------------------------------ phase 8: timers
    for (int i = 0; i < 2; i++) {
        thread GFighter& f = c.s.f[i];
        if (!f.alive) continue;
        f.cd_move = imax_(f.cd_move - 1, 0);
        f.cd_dash = imax_(f.cd_dash - 1, 0);
        f.cd_shout = imax_(f.cd_shout - 1, 0);
        for (int k = 0; k < NATK; k++) f.cd_attack[k] = imax_(f.cd_attack[k] - 1, 0);
        if ((f.state == RECOVERING || f.state == STUNNED) && f.state_end <= tick) f.state = IDLE;
        if (f.state == DASHING) {
            if (c.R->dash_recovery > 0) {
                f.state = RECOVERING;
                f.state_end = tick + c.R->dash_recovery;
            } else {
                f.state = IDLE;
            }
        }
        f.invulnerable = 0;
        if (f.power_until != NO_BUFF && f.power_until <= tick) f.power_until = NO_BUFF;
    }
    for (int pi = 0; pi < c.R->n_pads; pi++) {
        if (!c.s.pad_avail[pi] && c.s.pad_respawn[pi] <= tick + 1) c.s.pad_avail[pi] = 1;
    }
    check_end(c, tick);
    c.s.tick += 1;
}

// ---------------------------------------------------------------- grow3's fingerprint

struct Hsh {
    ulong a, b;
};
inline ulong rotl(ulong x, uint r) { return (x << r) | (x >> (64 - r)); }
inline void hadd(thread Hsh& h, long xv) {
    ulong x = (ulong)xv;
    h.a = rotl((h.a ^ x) * 0x9E3779B97F4A7C15UL, 29);
    h.b = (rotl(h.b, 31) ^ (x * 0xC2B2AE3D27D4EB4FUL)) * 0x165667B19E3779F9UL;
}
inline int iclamp(int v, int lo, int hi) { return imax_(lo, imin_(hi, v)); }

// What a fighter with `hp` left counts for (`window::counts`).
inline int counts(constant GRules& R, int hp) { return hp > 0 ? hp : -R.kill; }
inline int lead(thread const Ctx& c, int x) { return counts(*c.R, c.s.f[x].hp) - counts(*c.R, c.s.f[1 - x].hp); }

inline void parts(thread const TState& s, int r, thread GOut& o) {
    Hsh h = {0x243F6A8885A308D3UL, 0x13198A2E03707344UL};
    int ri = r;
    hadd(h, (long)r);
    hadd(h, (long)s.tick);
    hadd(h, (long)s.zone_radius);
    long res = -1;
    if (s.res_set) res = s.res_winner != 0 ? (long)s.res_winner + 1 : 0;
    hadd(h, res);
    for (int i = 0; i < 2; i++) {
        thread const GFighter& f = s.f[i];
        int power = f.power_until == NO_BUFF ? -2 : iclamp(f.power_until - s.tick, -1, ri + 1);
        hadd(h, (long)f.px);
        hadd(h, (long)f.py);
        hadd(h, (long)f.hp);
        hadd(h, (long)f.state);
        hadd(h, (long)iclamp(f.state_end - s.tick, -1, ri + 1));
        hadd(h, (long)f.ticks_outside);
        hadd(h, (long)f.invulnerable);
        hadd(h, (long)f.alive);
        hadd(h, (long)power);
        o.c[i * 8 + 0] = (short)iclamp(f.cd_move, 0, ri);
        o.c[i * 8 + 1] = (short)iclamp(f.cd_dash, 0, ri);
        o.c[i * 8 + 2] = (short)iclamp(f.cd_shout, 0, ri);
        for (int j = 0; j < NATK; j++) o.c[i * 8 + 3 + j] = (short)iclamp(f.cd_attack[j], 0, ri);
        o.c[i * 8 + 7] = 0;
    }
    hadd(h, (long)s.n_proj);
    for (int j = 0; j < s.n_proj; j++) {
        thread const GProj& p = s.p[j];
        hadd(h, (long)p.owner);
        hadd(h, (long)p.attack);
        hadd(h, (long)p.ox);
        hadd(h, (long)p.oy);
        hadd(h, (long)p.tx);
        hadd(h, (long)p.ty);
        hadd(h, (long)p.traveled);
        hadd(h, (long)p.max_travel);
        hadd(h, (long)p.ex);
        hadd(h, (long)p.ey);
        hadd(h, (long)p.speed);
        hadd(h, (long)p.damage);
        hadd(h, (long)p.bounces_left);
    }
    hadd(h, (long)s.n_areas);
    for (int j = 0; j < s.n_areas; j++) {
        thread const GArea& a = s.a[j];
        hadd(h, (long)a.owner);
        hadd(h, (long)a.attack);
        hadd(h, (long)a.px);
        hadd(h, (long)a.py);
        hadd(h, (long)a.ox);
        hadd(h, (long)a.oy);
        hadd(h, (long)a.launched);
        hadd(h, (long)a.explodes);
        hadd(h, (long)a.radius);
        hadd(h, (long)a.damage);
        hadd(h, (long)a.slow);
    }
    for (int k = 0; k < NPADS; k++) {
        hadd(h, (long)s.pad_avail[k]);
        hadd(h, s.pad_avail[k] ? 0 : (long)iclamp(s.pad_respawn[k] - s.tick, -1, ri + 2));
    }
    o.k_hi = h.a;
    o.k_lo = h.b;
}

// ---------------------------------------------------------------- the kernel

kernel void pairs(constant GRules* worlds [[buffer(0)]],
                  device const uchar* walls [[buffer(1)]],
                  device const uchar* blocked [[buffer(2)]],
                  device const uchar* los [[buffer(3)]],
                  device const GState* states [[buffer(4)]],
                  device const GReq* reqs [[buffer(5)]],
                  device GOut* outs [[buffer(6)]],
                  device GState* out_states [[buffer(7)]],
                  device GSum* sums [[buffer(8)]],
                  constant uint& n [[buffer(9)]],
                  constant uint& mode [[buffer(10)]],
                  device const GSweep* sweeps [[buffer(11)]],
                  device const GFlight* flights [[buffer(12)]],
                  uint gid [[thread_position_in_grid]]) {
    if (gid >= n) return;
    GReq q = reqs[gid];
    CTX(c)
    c.R = &worlds[(q.meta >> 9) & 127];
    c.walls = walls;
    c.blocked = blocked;
    c.los = los;
    c.sweeps = sweeps;
    c.flights = flights + (ulong)q.pos * GP;
    // only what is live: most of the state is empty shot and frost slots
    device const GState& in = states[q.pos];
    c.s.seed = in.seed;
    c.s.rng = in.rng;
    c.s.tick = in.tick;
    c.s.n_proj = in.n_proj;
    c.s.n_areas = in.n_areas;
    c.s.next_id = in.next_id;
    c.s.zone_radius = in.zone_radius;
    c.s.res_set = in.res_set;
    c.s.res_winner = in.res_winner;
    c.s.res_reason = in.res_reason;
    c.s.res_final = in.res_final;
    c.s.pad0 = 0;
    c.s.f[0] = in.f[0];
    c.s.f[1] = in.f[1];
    if ((mode & 1) == 1) {
        for (int j = 0; j < TP; j++) c.s.p[j] = GProj{0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0};
        for (int j = 0; j < GA; j++) c.s.a[j] = GArea{0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0};
    }
    int np_in = min(max(in.n_proj, 0), TP);
    int na_in = min(max(in.n_areas, 0), GA);
    for (int j = 0; j < np_in; j++) c.s.p[j] = in.p[j];
    c.n_in = np_in;
    for (int j = 0; j < na_in; j++) c.s.a[j] = in.a[j];
    for (int k = 0; k < NPADS; k++) {
        c.s.pad_avail[k] = in.pad_avail[k];
        c.s.pad_respawn[k] = in.pad_respawn[k];
    }
    c.hp_lost[0] = 0;
    c.hp_lost[1] = 0;
    c.slam[0] = 0;
    c.slam[1] = 0;
    c.flags = 0;
    c.who = -1;
    int r = (int)(q.meta & 255);
    int x = (int)((q.meta >> 8) & 1);
    if (c.s.n_proj > GP || c.s.n_areas > GA || c.s.n_proj < 0 || c.s.n_areas < 0) {
        c.flags |= F_INPUT;
    }
    GOut o;
    o.g = 0;
    o.k_hi = 0;
    o.k_lo = 0;
    for (int k = 0; k < 16; k++) o.c[k] = 0;
    if (c.flags == 0) {
        int before = lead(c, x);
        Turn t0 = decode(c, q.t0);
        Turn t1 = decode(c, q.t1);
        if (c.flags == 0 && (mode & 2) == 0) step(c, t0, t1, mode);
        if (c.flags == 0) {
            o.g = lead(c, x) - before;
            if ((q.meta >> 16) & 1) {
                // lead only: no fingerprint, and only the gain and flags are written
                outs[gid].g = o.g;
                outs[gid].flags = c.flags;
                return;
            }
            if ((mode & 4) == 0) {
                parts(c.s, r, o);
            } else {
                o.k_lo = (ulong)c.s.f[0].px ^ ((ulong)c.s.f[1].hp << 20) ^ ((ulong)c.s.n_proj << 40);
            }
        }
    }
    o.flags = c.flags;
    outs[gid] = o;
    if ((mode & 1) == 1) {
        give(out_states[gid], c.s);
        GSum sm;
        sm.hp_lost[0] = c.hp_lost[0];
        sm.hp_lost[1] = c.hp_lost[1];
        sm.slam[0] = c.slam[0];
        sm.slam[1] = c.slam[1];
        sums[gid] = sm;
    }
}
