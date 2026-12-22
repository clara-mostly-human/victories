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

#define GP 8   // shots in the air this port holds (the engine: 16)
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
    int walls_off, los_off, pad1, pad2;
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
    // what the one tick after this one is worth (the bits of a double), where the table of
    // one-tick games has it; UNKNOWN else, or when it was not asked for
    ulong v;
};
constant ulong UNKNOWN = 0x7FF8000000000001UL;

// What grow3's one-tick key (`marshal::onetick::OneTick`) knows of a world beyond the rules.
struct GLast {
    ulong rules, map;
    int shot, burst, fly, push, wide, walls_off;
};

struct GSum {
    int hp_lost[2];
    int slam[2];
};

// The first tick of a new shot's flight from (0, 0) in one direction (per world and shot
// attack, worked out by the host with the engine's own ray code): the tiles it sweeps, in
// order, each with where the shot enters it (rounded up), and where it ends if nothing stops it.
#define SWD 32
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
    // the open tiles `after` sweeps in the tick after this one
    int n_next;
    short nx[SWT];
    short ny[SWT];
};

// The second tick of a new shot's flight, if no wall turned it in its first: its tiles from
// where it was fired.
struct GSweep2 {
    int n;
    char tx[SWT];
    char ty[SWT];
};

static_assert(sizeof(GFighter) == 68, "GFighter");
static_assert(sizeof(GProj) == 64, "GProj");
static_assert(sizeof(GArea) == 48, "GArea");
static_assert(sizeof(GState) == 56 + 136 + 64 * GP + 48 * GA + 64, "GState");
static_assert(sizeof(GOut) == 64, "GOut");
static_assert(sizeof(GLast) == 40, "GLast");
static_assert(sizeof(GSweep2) == 4 + 2 * SWT, "GSweep2");
static_assert(sizeof(GSweep) == 28 + 2 * SWT + 4 * SWT, "GSweep");
static_assert(sizeof(GFlight) == 12 + 8 * SWT + 64, "GFlight");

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

constant int NEW_ON = 100;
constant int NEW_BACK = 101;

struct Ctx {
    constant GRules* R;
    device const GSweep* sweeps;
    device const GFlight* flights;
    device const uchar* walls;
    device const uchar* blocked;
    device const uchar* los;
    device const GLast* last;
    device const ulong* last_walls;
    device const GSweep2* sweeps2;
    // where the next tiles of each shot now in the air are found: the host's flight `sref`, or
    // NEW_ON a new shot flying on, NEW_BACK one a wall turned
    int sref[GP];
    GState s;
    int hp_lost[2];
    int slam[2];
    uint flags;
    int n_in;
};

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
            amount = (int)ldiv_e((long)amount * (long)c.R->power_num, (long)c.R->power_den);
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
                if (n >= GP) {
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
                c.s.n_proj += 1;
                c.s.next_id += 1;
            }
        }
    }

    // shots in flight, in id order: those in the air at the start of the tick from the host's
    // flights, those fired this tick from the sweep table
    if ((mode & 8) != 0) c.s.n_proj = 0;
    if (c.s.n_proj > 0) {
        int n = c.s.n_proj;
        int kept = 0;
        for (int j = 0; j < n; j++) {
            int hit = -1;
            int owner = c.s.p[j].owner;
            int dmg = c.s.p[j].damage;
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
                    c.sref[kept] = j;
                    kept++;
                }
            } else {
                GProj p = c.s.p[j];
                int still = fly_new(c, p, hit);
                if (c.flags != 0) return;
                if (still) {
                    c.s.p[kept] = p;
                    c.sref[kept] = p.traveled == 0 ? NEW_BACK : NEW_ON;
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

inline int lead(thread const GState& s, int x) {
    return imax_(s.f[x].hp, 0) - imax_(s.f[1 - x].hp, 0);
}

inline void parts(thread const GState& s, int r, thread GOut& o) {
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

// ---------------------------------------------------------------- the last tick's key

inline ulong hi_bits(ulong a, uint r) { return a ^ (a >> r); }

struct Sum2 {
    ulong a, b;
};
inline void sum_add(thread Sum2& s, ulong what, int dx, int dy, int v) {
    ulong x = (what << 56) | ((ulong)(dx + 512) << 44) | ((ulong)(dy + 512) << 32) | (ulong)(uint)v;
    ulong a = (x ^ 0x2545F4914F6CDD1DUL) * 0x9E3779B97F4A7C15UL;
    a = hi_bits(a, 32) * 0xD6E8FEB86659FD93UL;
    ulong b = (x ^ 0xA0761D6478BD642FUL) * 0xE7037ED1A0B428DBUL;
    b = hi_bits(b, 29) * 0x8EBC6AF09C88C6E3UL;
    s.a += hi_bits(a, 32);
    s.b += hi_bits(b, 32);
}

inline int powered(thread const Ctx& c, int v) {
    if (c.R->pickups_on && c.R->has_power) return (int)ldiv_e((long)v * (long)c.R->power_num, (long)c.R->power_den);
    return v;
}
inline int dealt(thread const Ctx& c, int v) { return imax_(v - c.R->armor, 1); }

// How many open tiles shot `j` sweeps in the coming tick (up to a wall), into tx, ty.
inline int next_tiles(thread Ctx& c, int j, thread int* tx, thread int* ty) {
    int ref = c.sref[j];
    if (ref < GP) {
        device const GFlight& f = c.flights[ref];
        if (f.n_next < 0) {
            c.flags |= F_RAY;
            return 0;
        }
        for (int k = 0; k < f.n_next; k++) {
            tx[k] = f.nx[k];
            ty[k] = f.ny[k];
        }
        return f.n_next;
    }
    thread const GProj& p = c.s.p[j];
    int off = c.R->sweep_off[p.attack];
    int ddx = p.tx - p.ox, ddy = p.ty - p.oy;
    if (off < 0 || iabs_(ddx) > SWD || iabs_(ddy) > SWD) {
        c.flags |= F_RAY;
        return 0;
    }
    int at = off + (ddy + SWD) * SWS + (ddx + SWD);
    int n = 0;
    if (ref == NEW_ON) {
        device const GSweep2& w = c.sweeps2[at];
        if (w.n < 0) {
            c.flags |= F_RAY;
            return 0;
        }
        for (int k = 0; k < w.n; k++) {
            int x = p.ox + (int)w.tx[k], y = p.oy + (int)w.ty[k];
            if (is_wall(c, x, y)) break;
            tx[n] = x;
            ty[n] = y;
            n++;
        }
    } else {
        device const GSweep& w = c.sweeps[at];
        if (w.n < 0 || p.max_travel < w.sb) {
            c.flags |= F_RAY;
            return 0;
        }
        for (int k = 0; k < w.n; k++) {
            int x = p.ox + (int)w.tx[k], y = p.oy + (int)w.ty[k];
            if (is_wall(c, x, y)) break;
            tx[n] = x;
            ty[n] = y;
            n++;
        }
    }
    return n;
}

// `OneTick::key`, line by line: everything that can change what the next tick alone is worth.
inline Hsh key1(thread Ctx& c, int x) {
    device const GLast& L = *c.last;
    bool has[2][2] = {{false, false}, {false, false}};
    for (int i = 0; i < 2; i++) {
        thread const GFighter& f = c.s.f[i];
        if (f.state != IDLE) continue;
        for (int j = 0; j < c.R->n_attacks; j++) {
            if (f.cd_attack[j] > 0) continue;
            if (c.R->atk_kind[j] == K_PROJ) has[i][0] = true;
            if (c.R->atk_kind[j] == K_BURST) has[i][1] = true;
        }
    }
    int own[2];
    for (int i = 0; i < 2; i++) {
        thread const GFighter& f = c.s.f[i];
        own[i] = f.state != IDLE ? 0 : (f.cd_dash <= 0 ? imax_(c.R->dash_distance, 1) : (f.cd_move <= 0 ? 1 : 0));
    }
    int apart = cheb(c.s.f[0].px, c.s.f[0].py, c.s.f[1].px, c.s.f[1].py);
    bool meet = apart <= own[0] + own[1] + 1;
    bool burst[2] = {has[0][1] && meet, has[1][1] && meet};
    int far[2] = {own[0] + (burst[1] ? L.push : 0), own[1] + (burst[0] ? L.push : 0)};
    bool near = apart <= far[0] + far[1] + L.fly + 1;
    bool gun[2] = {has[0][0] && near, has[1][0] && near};
    Hsh h = {0x5BD1E9959D1CA3E5UL ^ L.rules, 0x27D4EB2F165667C5UL};
    if (meet || gun[0] || gun[1]) {
        int ax = c.s.f[x].px, ay = c.s.f[x].py, bx = c.s.f[1 - x].px, by = c.s.f[1 - x].py;
        hadd(h, ((long)x << 40) | ((long)(bx - ax + 512) << 20) | (long)(by - ay + 512));
        if ((gun[0] || gun[1]) && !(apart <= c.R->sight_radius && has_los(c, c.s.f[0].px, c.s.f[0].py, c.s.f[1].px, c.s.f[1].py))) {
            hadd(h, (long)L.map);
            hadd(h, ((long)ax << 20) | (long)ay);
        }
    } else {
        hadd(h, ((long)x << 40) | (1L << 41));
    }
    int heal = c.R->pickups_on && c.R->has_health ? c.R->health_amount : 0;
    int tx[SWT], ty[SWT];
    for (int q = 0; q < 2; q++) {
        int i = q == 0 ? x : 1 - x;
        int o = 1 - i;
        thread const GFighter& f = c.s.f[i];
        bool idle = f.state == IDLE;
        int r = far[i];
        Sum2 sum = {0, 0};
        int most = 0;
        bool hurt = false;
        for (int j = 0; j < c.s.n_proj; j++) {
            thread const GProj& p = c.s.p[j];
            if (p.owner != o || cheb(p.px, p.py, f.px, f.py) > r + imax_(p.speed, 1) + 1) continue;
            int n = next_tiles(c, j, tx, ty);
            bool on = false;
            for (int k = 0; k < n; k++) {
                int dx = tx[k] - f.px, dy = ty[k] - f.py;
                if (imax_(iabs_(dx), iabs_(dy)) > r) continue;
                sum_add(sum, 2, dx, dy, p.damage);
                on = true;
            }
            if (on) {
                hurt = true;
                most += powered(c, dealt(c, p.damage));
            }
        }
        for (int j = 0; j < c.s.n_areas; j++) {
            GArea a = c.s.a[j];
            if (a.owner != o || a.explodes != c.s.tick || cheb(a.px, a.py, f.px, f.py) > r + a.radius) continue;
            for (int dy = -a.radius; dy <= a.radius; dy++) {
                for (int dx = -a.radius; dx <= a.radius; dx++) {
                    int px = a.px + dx, py = a.py + dy;
                    if (cheb(px, py, f.px, f.py) <= r && in_blast(c, a.px, a.py, a.radius, px, py)) sum_add(sum, 2, px - f.px, py - f.py, a.damage);
                }
            }
            hurt = true;
            most += powered(c, dealt(c, a.damage));
        }
        int wide = r + (gun[i] ? L.fly : 0);
        if (wide > L.wide || !in_bounds(c, f.px, f.py)) {
            c.flags |= F_INPUT;
            return h;
        }
        int w = L.walls_off + 2 * ((f.py * c.R->w + f.px) * (L.wide + 1) + wide);
        sum.a += c.last_walls[w];
        sum.b += c.last_walls[w + 1];
        int pads = 0;
        for (int k = 0; k < c.R->n_pads; k++) {
            if (!c.s.pad_avail[k] || cheb(c.R->pad_x[k], c.R->pad_y[k], f.px, f.py) > r) continue;
            int health = c.R->pad_kind[k] == 0 ? 1 : 0;
            pads += health;
            sum_add(sum, 3, c.R->pad_x[k] - f.px, c.R->pad_y[k] - f.py, health);
        }
        int zr = c.s.zone_radius;
        int edge[4] = {f.px - c.R->cx + zr, c.R->cx + zr - f.px, f.py - c.R->cy + zr, c.R->cy + zr - f.py};
        int zone = 0;
        if (edge[0] < r || edge[1] < r || edge[2] < r || edge[3] < r) {
            zone = c.R->z_dbase + c.R->z_dstep * idiv_e(f.ticks_outside, c.R->z_dstep_ticks);
            long a = zone;
            for (int k = 0; k < 4; k++) a = (a << 8) | (long)(iclamp(edge[k], -r - 1, r) + 64);
            hadd(h, a);
            most += zone;
        }
        if (gun[o]) most += L.shot;
        if (burst[o]) most += L.burst;
        bool hit = hurt || gun[o] || burst[o];
        long hp = (f.hp <= most || (pads > 0 && f.hp + heal * pads > c.R->max_hp)) ? (long)f.hp + 1 : 0;
        hadd(h, (long)(idle && f.cd_move <= 0) | ((long)(idle && f.cd_dash <= 0) << 1) | ((long)burst[i] << 2) | ((long)gun[i] << 3) | ((long)(f.invulnerable != 0) << 4)
                    | ((long)(hit && c.s.f[o].power_until != NO_BUFF) << 5) | ((long)(zone != 0) << 6) | ((long)r << 8) | ((long)wide << 16) | (hp << 24));
        hadd(h, (long)sum.a);
        hadd(h, (long)sum.b);
    }
    return h;
}

// The one-tick game under `h` in the shared table (`marshal::onetick::Cache`): false when it
// is not there. A slot half written matches no key.
inline bool game(device const ulong* games, ulong mask, Hsh h, thread ulong& v, thread int* floor) {
    device const ulong* s = games + 4 * (h.a & mask);
    ulong a = s[0], b = s[1], w = s[2], l = s[3];
    if ((a ^ w) != h.a || (b ^ rotl(l, 17) ^ w) != h.b) return false;
    v = w;
    floor[0] = (int)(uint)(l >> 32);
    floor[1] = (int)(uint)l;
    return true;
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
                  device const GLast* lasts [[buffer(13)]],
                  device const ulong* last_walls [[buffer(14)]],
                  device const GSweep2* sweeps2 [[buffer(15)]],
                  device const ulong* games [[buffer(16)]],
                  constant ulong& games_mask [[buffer(17)]],
                  uint gid [[thread_position_in_grid]]) {
    if (gid >= n) return;
    GReq q = reqs[gid];
    Ctx c;
    c.R = &worlds[(q.meta >> 9) & 127];
    c.walls = walls;
    c.blocked = blocked;
    c.los = los;
    c.sweeps = sweeps;
    c.flights = flights + (ulong)q.pos * GP;
    c.last = &lasts[(q.meta >> 9) & 127];
    c.last_walls = last_walls;
    c.sweeps2 = sweeps2;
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
        for (int j = 0; j < GP; j++) c.s.p[j] = GProj{0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0};
        for (int j = 0; j < GA; j++) c.s.a[j] = GArea{0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0};
    }
    int np_in = min(max(in.n_proj, 0), GP);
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
    o.v = UNKNOWN;
    if (c.flags == 0) {
        int before = lead(c.s, x);
        Turn t0 = decode(c, q.t0);
        Turn t1 = decode(c, q.t1);
        if (c.flags == 0 && (mode & 2) == 0) step(c, t0, t1, mode);
        if (c.flags == 0) {
            o.g = lead(c.s, x) - before;
            if ((q.meta >> 16) & 1) {
                // lead only: no fingerprint, and only the gain and flags are written
                outs[gid].g = o.g;
                outs[gid].flags = c.flags;
                return;
            }
            if ((mode & 4) == 0) {
                parts(c.s, r, o);
                if ((q.meta >> 17) & 1) {
                    // what the tick after is worth, where it is known (0 once the match is over)
                    if (c.s.res_set) {
                        o.v = 0;
                    } else {
                        Hsh h = key1(c, x);
                        int fl[2];
                        ulong v;
                        if ((mode & 16) != 0) {
                            // --check: the key itself
                            o.v = h.a ^ rotl(h.b, 1);
                        } else if (c.flags == 0 && game(games, games_mask, h, v, fl)) {
                            o.v = v;
                        }
                        // (a key this port cannot make only leaves the worth unknown)
                        if ((mode & 16) == 0) c.flags = 0;
                    }
                }
            } else {
                o.k_lo = (ulong)c.s.f[0].px ^ ((ulong)c.s.f[1].hp << 20) ^ ((ulong)c.s.n_proj << 40);
            }
        }
    }
    o.flags = c.flags;
    outs[gid] = o;
    if ((mode & 1) == 1) {
        out_states[gid] = c.s;
        GSum sm;
        sm.hp_lost[0] = c.hp_lost[0];
        sm.hp_lost[1] = c.hp_lost[1];
        sm.slam[0] = c.slam[0];
        sm.slam[1] = c.slam[1];
        sums[gid] = sm;
    }
}
