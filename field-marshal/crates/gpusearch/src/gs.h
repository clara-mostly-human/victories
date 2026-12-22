// The game step, the network's inputs, the turn lists and the search tree of the learned search, written once: this file
// compiles as Metal (the graphics chip) and as C++ (the checks on any machine). Every rule here is a port of the Rust
// engine (step.rs, pvnet.rs, pvsearch.rs) and is checked against it position by position.
//
// Words: a position is `GPos` (132 bytes, where the engine's `State` is 1.4 KB). A turn is the engine's packed turn
// (`RawTurn::pack`, 32 bits). A shot in the air is where it left from, its direction (a number into a table of directions)
// and how many ticks it has flown; the tiles it sweeps in a tick come from a table the host fills with the engine's own ray
// code, so there is no ray arithmetic here.

#ifndef __METAL_VERSION__
#include <cmath>
#include <cstdint>
#include <cstring>
#include <algorithm>
#define device
#define constant const
#define thread
#define threadgroup
typedef unsigned char uchar;
typedef unsigned short ushort;
typedef unsigned int uint;
typedef signed char schar;
using std::exp;
using std::fabs;
using std::log;
using std::sqrt;
using std::tanh;
using std::ceil;
using std::floor;
using std::fmax;
using std::max;
using std::min;
#else
typedef char schar;
#endif

#define GPADS 4
#define GSHOTS 8
#define GAREAS 2
#define GATK 3
#define SWT 6          /* tiles in one tick of a shot's flight */
#define LOSR 8
#define LOSS 17
#define REACHN 30      /* directions up to 30 tiles off a side have a number of their own */
#define DIRW 61
#define DIR_EXTRA (DIRW * DIRW)
#define TURNS_MAX 160  /* room for the turns of one list: MOVES * MOVE_TURNS and a few */
#define KINDS 68       /* kinds of turn the network has a number for */
#define NET_IN 643
#define CAPIN 192

#define ST_IDLE 0
#define ST_DASHING 1
#define ST_RECOVERING 2
#define ST_STUNNED 3
#define ST_DEAD 4
#define AK_PROJ 0
#define AK_AREA 1
#define AK_BURST 2
#define NO_POWER (-1)

struct GF {
    uchar px, py, hp, st;
    short st_end, outside, power;  // power: last tick of the buff, -1 none
    ushort dealt;
    uchar cd_move, cd_dash, cd_atk[GATK], pad;
};
struct GShot {
    uchar meta;  // bit 0 owner, bits 1-2 bounces left, bits 3-5 attack
    uchar k;     // ticks flown on this leg
    uchar px, py, ox, oy;
    ushort dir;
};
struct GArea {
    uchar owner, attack, px, py;
    short launched, explodes;
};
struct GPos {
    short tick;
    uchar zone, n_shot, n_area, avail;  // avail: one bit a pad
    uchar result;                       // 0 goes on, 1 fighter 0 won, 2 fighter 1 won, 3 a draw
    uchar flags;                        // set when something did not fit (the host must not use the position)
    short respawn[GPADS];
    GF f[2];
    GShot s[GSHOTS];
    GArea a[GAREAS];
};

// one tick of a shot's flight: the tiles it sweeps, in order, and the tile it ends on, all from its origin
struct GSweep {
    schar n;
    schar t[2 * SWT];
    schar ex, ey;
    schar pad;
};
struct GDir {
    short dx, dy;
};

struct GRules {
    int w, h, cx, cy, n_pads, max_ticks, max_hp, move_cd, sight, armor, n_atk;
    int dash_dist, dash_cd, dash_rec, slam_dmg, slam_stun, coll_dmg;
    int z_start, z_interval, z_step, z_min, z_dbase, z_dstep, z_dticks;
    int health_amount, health_respawn, power_dur, power_respawn, power_num, power_den;
    int kmax;  // ticks of flight the sweep table holds for a direction
    int ak[GATK], ad[GATK], acd[GATK], arange[GATK], aspeed[GATK], abounce[GATK], afuse[GATK], aradius[GATK], aslow[GATK], apush[GATK];
    int kind_of[3];  // the attack of each kind (shot, frost, burst), -1 none
    int pad_x[GPADS], pad_y[GPADS], pad_kind[GPADS];  // kind 0 health, 1 power
};

// what an attack may be aimed at when the other is out of sight (`PvConfig::blind_tiles`, `corner`)
struct GAims {
    int n[2];
    int x[2][3], y[2][3];
    int corner[2];
};

// everything that does not change during a match
struct World {
    constant GRules* R;
    device const uchar* walls;    // w * h
    device const uchar* blocked;  // w * h, a bit a direction
    device const uchar* los;      // w * h * 17 * 17
    device const ulong* near7;    // w * h, the 7 x 7 walls around
    device const GSweep* sweeps;  // direction * kmax
    device const GDir* dirs;
    device const schar* reach;    // from * to * 2
    device const schar* bounce;
    bool sums;                    // how `encode` lists what hangs on tiles alone
};

constant int DXS[8] = {0, 1, 1, 1, 0, -1, -1, -1};
constant int DYS[8] = {-1, -1, 0, 1, 1, 1, 0, -1};

inline int iabs_(int a) { return a < 0 ? -a : a; }
inline int imin_(int a, int b) { return a < b ? a : b; }
inline int imax_(int a, int b) { return a > b ? a : b; }
inline int iclamp_(int v, int lo, int hi) { return imax_(lo, imin_(hi, v)); }
inline int isign_(int a) { return a > 0 ? 1 : (a < 0 ? -1 : 0); }
inline int cheb(int ax, int ay, int bx, int by) { return imax_(iabs_(ax - bx), iabs_(ay - by)); }

// ---------------------------------------------------------------- the map

inline bool in_bounds(thread const World& c, int x, int y) { return x >= 0 && y >= 0 && x < c.R->w && y < c.R->h; }
inline bool is_wall(thread const World& c, int x, int y) { return !in_bounds(c, x, y) || c.walls[y * c.R->w + x] != 0; }
// (a fighter always stands on the board)
inline bool step_blocked(thread const World& c, int x, int y, int dir) { return (c.blocked[y * c.R->w + x] >> dir) & 1; }
// (both on the board; farther apart than 8 is never asked: sight is 8, a frost's square is 1)
inline bool has_los(thread const World& c, int ax, int ay, int bx, int by) {
    return c.los[(ay * c.R->w + ax) * LOSS * LOSS + (by - ay + LOSR) * LOSS + (bx - ax + LOSR)] != 0;
}
inline bool sees(thread const World& c, int ax, int ay, int bx, int by) {
    return cheb(ax, ay, bx, by) <= c.R->sight && has_los(c, ax, ay, bx, by);
}
inline bool in_blast(thread const World& c, int px, int py, int radius, int x, int y) {
    return cheb(px, py, x, y) <= radius && !is_wall(c, x, y) && has_los(c, px, py, x, y);
}

inline int octant(int dx, int dy) {
    if (dx == 0 && dy == 0) return -1;
    long ax = iabs_(dx), ay = iabs_(dy);
    if (ay * 100000000L < ax * 41421356L) return dx > 0 ? 2 : 6;
    if (ax * 100000000L < ay * 41421356L) return dy > 0 ? 4 : 0;
    if (dx > 0) return dy > 0 ? 3 : 1;
    return dy > 0 ? 5 : 7;
}

// ---------------------------------------------------------------- one tick

inline int dir_flip(int id, bool x, bool y) {
    if (id >= DIR_EXTRA) return DIR_EXTRA + ((id - DIR_EXTRA) ^ ((x ? 1 : 0) | (y ? 2 : 0)));
    int dx = id % DIRW - REACHN, dy = id / DIRW - REACHN;
    return ((y ? -dy : dy) + REACHN) * DIRW + (x ? -dx : dx) + REACHN;
}

inline int damage(thread const World& c, thread GPos& s, int target, int amount, int attacker) {
    if (attacker >= 0 && s.f[attacker].power != NO_POWER) amount = amount * c.R->power_num / c.R->power_den;
    int dealt = imin_((int)s.f[target].hp, amount);
    s.f[target].hp = (uchar)(s.f[target].hp - dealt);
    if (attacker >= 0) s.f[attacker].dealt = (ushort)(s.f[attacker].dealt + dealt);
    return dealt;
}
inline int hit_damage(int base, int armor) { return imax_(base - armor, 1); }

// who moves when both want to: bit 0 fighter 0, bit 1 fighter 1
inline int resolve(bool h0, int t0x, int t0y, bool h1, int t1x, int t1y, int p0x, int p0y, int p1x, int p1y) {
    bool ok0 = h0, ok1 = h1;
    if (h0 && h1) {
        bool same = t0x == t1x && t0y == t1y;
        bool swap = t0x == p1x && t0y == p1y && t1x == p0x && t1y == p0y;
        if (same || swap) return 0;
    }
    // into a tile whose holder stays there: stopped
    for (int again = 0; again < 2; again++) {
        if (ok0 && t0x == p1x && t0y == p1y && !ok1) ok0 = false;
        if (ok1 && t1x == p0x && t1y == p0y && !ok0) ok1 = false;
    }
    return (ok0 ? 1 : 0) | (ok1 ? 2 : 0);
}

inline int stocked_pad(thread const World& c, thread const GPos& s, int x, int y) {
    for (int i = 0; i < c.R->n_pads; i++) {
        if (((s.avail >> i) & 1) != 0 && c.R->pad_x[i] == x && c.R->pad_y[i] == y) return i;
    }
    return -1;
}
inline void grant_power(thread GPos& s, int i, int until) { s.f[i].power = (short)imax_((int)s.f[i].power, until); }
// fighter i takes pad pi; returns the last tick of the power to give it, -1 for none
inline int take_pad(thread const World& c, thread GPos& s, int pi, int i, int tick) {
    s.avail = (uchar)(s.avail & ~(1 << pi));
    if (c.R->pad_kind[pi] == 0) {
        s.respawn[pi] = (short)(tick + c.R->health_respawn);
        s.f[i].hp = (uchar)imin_(c.R->max_hp, (int)s.f[i].hp + c.R->health_amount);
        return -1;
    }
    s.respawn[pi] = (short)(tick + c.R->power_respawn);
    return tick + c.R->power_dur - 1;
}
inline void pads_underfoot(thread const World& c, thread GPos& s, int tick) {
    if (s.avail == 0) return;
    for (int i = 0; i < c.R->n_pads; i++) {
        if (((s.avail >> i) & 1) == 0) continue;
        int x = c.R->pad_x[i], y = c.R->pad_y[i];
        int who = s.f[0].px == x && s.f[0].py == y ? 0 : (s.f[1].px == x && s.f[1].py == y ? 1 : -1);
        if (who < 0) continue;
        int until = take_pad(c, s, i, who, tick);
        if (until >= 0) grant_power(s, who, until);
    }
}
inline int slow_penalty(thread const World& c, thread const GPos& s, int i, int tick) {
    int penalty = 0;
    for (int j = 0; j < s.n_area; j++) {
        int slow = c.R->aslow[s.a[j].attack];
        if (slow <= penalty || tick <= s.a[j].launched || tick > s.a[j].explodes || s.a[j].owner == i) continue;
        if (!in_blast(c, s.a[j].px, s.a[j].py, c.R->aradius[s.a[j].attack], s.f[i].px, s.f[i].py)) continue;
        penalty = slow;
    }
    return penalty;
}
inline int zone_at(thread const World& c, int tick) {
    int cx = c.R->cx, cy = c.R->cy, w = c.R->w, h = c.R->h;
    int full = imax_(imax_(cx, w - 1 - cx), imax_(cy, h - 1 - cy));
    if (tick < c.R->z_start) return full;
    int shrinks = (tick - c.R->z_start) / c.R->z_interval;
    return imin_(full, imax_(c.R->z_min, (imax_(w, h) + 1) / 2 - c.R->z_step * shrinks));
}

struct GTurn {
    int mv, dash, atk, tx, ty;  // -1 none
};
inline GTurn decode(uint code) {
    GTurn t;
    t.mv = (int)(code & 15) - 2;
    t.dash = (int)((code >> 4) & 15) - 2;
    uint a = code >> 8;
    t.atk = (a & 7) >= 2 ? (int)((a >> 3) & 7) : -1;
    t.tx = (int)((a >> 6) & 255) - 64;
    t.ty = (int)((a >> 14) & 255) - 64;
    if ((a & 7) != 4) t.tx = t.ty = 0;
    return t;
}
inline uint code_attack(int atk, int tx, int ty) { return (4u | ((uint)atk << 3) | ((uint)(tx + 64) << 6) | ((uint)(ty + 64) << 14)) << 8; }
inline uint code_burst(int atk) { return (2u | ((uint)atk << 3)) << 8; }
#define F_SHOTS 1
#define F_AREAS 2
#define F_DIR 4

// `s` one tick on, with the turns t0 and t1 (every turn as the turn lists make them)
inline void step(thread const World& c, thread GPos& s, uint c0, uint c1) {
    int tick = s.tick;
    GTurn t[2];
    t[0] = decode(c0);
    t[1] = decode(c1);
    bool invuln[2] = {false, false};
    // what each may do
    for (int i = 0; i < 2; i++) {
        thread const GF& f = s.f[i];
        if (f.st != ST_IDLE) t[i].mv = t[i].dash = t[i].atk = -1;
        if (t[i].mv >= 0 && (f.cd_move > 0 || step_blocked(c, f.px, f.py, t[i].mv))) t[i].mv = -1;
        if (t[i].dash >= 0 && f.cd_dash > 0) t[i].dash = -1;
        if (t[i].atk >= 0 && f.cd_atk[t[i].atk] > 0) t[i].atk = -1;
    }
    pads_underfoot(c, s, tick);

    // dashes, a tile at a time
    if (t[0].dash >= 0 || t[1].dash >= 0) {
        int claim[GPADS];
        for (int p = 0; p < GPADS; p++) claim[p] = -1;
        int order[GPADS], n_claims = 0;
        bool active[2];
        for (int i = 0; i < 2; i++) {
            active[i] = t[i].dash >= 0;
            if (active[i]) {
                s.f[i].st = ST_DASHING;
                invuln[i] = true;
                s.f[i].cd_dash = (uchar)c.R->dash_cd;
            }
        }
        for (int k = 0; k < c.R->dash_dist && (active[0] || active[1]); k++) {
            int tx[2] = {-9, -9}, ty[2] = {-9, -9};
            for (int i = 0; i < 2; i++) {
                if (!active[i]) continue;
                if (step_blocked(c, s.f[i].px, s.f[i].py, t[i].dash)) {
                    active[i] = false;
                    continue;
                }
                tx[i] = s.f[i].px + DXS[t[i].dash];
                ty[i] = s.f[i].py + DYS[t[i].dash];
            }
            int ok = resolve(active[0], tx[0], ty[0], active[1], tx[1], ty[1], s.f[0].px, s.f[0].py, s.f[1].px, s.f[1].py);
            for (int i = 0; i < 2; i++) {
                if (!active[i]) continue;
                if (((ok >> i) & 1) == 0) {
                    active[i] = false;
                    continue;
                }
                s.f[i].px = (uchar)tx[i];
                s.f[i].py = (uchar)ty[i];
                int pi = stocked_pad(c, s, tx[i], ty[i]);
                if (pi >= 0) {
                    s.avail = (uchar)(s.avail & ~(1 << pi));
                    claim[pi] = i;
                    order[n_claims++] = pi;
                }
            }
        }
        for (int q = 0; q < n_claims; q++) {
            int who = claim[order[q]];
            int until = take_pad(c, s, order[q], who, tick);
            if (until >= 0) grant_power(s, who, until);
        }
    }

    // steps
    {
        int tx[2] = {-9, -9}, ty[2] = {-9, -9};
        for (int i = 0; i < 2; i++) {
            if (t[i].mv < 0) continue;
            s.f[i].cd_move = (uchar)(c.R->move_cd + slow_penalty(c, s, i, tick));
            tx[i] = s.f[i].px + DXS[t[i].mv];
            ty[i] = s.f[i].py + DYS[t[i].mv];
        }
        int ok = resolve(t[0].mv >= 0, tx[0], ty[0], t[1].mv >= 0, tx[1], ty[1], s.f[0].px, s.f[0].py, s.f[1].px, s.f[1].py);
        for (int i = 0; i < 2; i++) {
            if ((ok >> i) & 1) {
                s.f[i].px = (uchar)tx[i];
                s.f[i].py = (uchar)ty[i];
            }
        }
    }
    pads_underfoot(c, s, tick);

    // attacks: judged from where the fighter ended its movement
    int aimx[2] = {0, 0}, aimy[2] = {0, 0};
    for (int i = 0; i < 2; i++) {
        int ai = t[i].atk;
        if (ai < 0) continue;
        int x = s.f[i].px, y = s.f[i].py;
        if (c.R->ak[ai] != AK_BURST) {
            bool bad = t[i].tx == x && t[i].ty == y;
            if (c.R->ak[ai] == AK_AREA) {
                bad = bad || cheb(x, y, t[i].tx, t[i].ty) > c.R->arange[ai] || is_wall(c, t[i].tx, t[i].ty) || !sees(c, x, y, t[i].tx, t[i].ty);
            }
            if (bad) {
                t[i].atk = -1;
                continue;
            }
            aimx[i] = t[i].tx - x;
            aimy[i] = t[i].ty - y;
        }
        s.f[i].cd_atk[ai] = (uchar)c.R->acd[ai];
    }
    {
        // every burst's ring is fixed before any push moves anyone
        bool hit[2] = {false, false};
        int later[2] = {-1, -1};
        for (int i = 0; i < 2; i++) {
            if (t[i].atk >= 0 && c.R->ak[t[i].atk] == AK_BURST) {
                hit[i] = !invuln[1 - i] && cheb(s.f[i].px, s.f[i].py, s.f[1 - i].px, s.f[1 - i].py) == 1;
            }
        }
        for (int i = 0; i < 2; i++) {
            if (!hit[i]) continue;
            int o = 1 - i, ai = t[i].atk;
            damage(c, s, o, hit_damage(c.R->ad[ai], c.R->armor), i);
            int dir = octant((int)s.f[o].px - s.f[i].px, (int)s.f[o].py - s.f[i].py);
            if (dir < 0) continue;
            for (int k = 0; k < c.R->apush[ai]; k++) {
                if (step_blocked(c, s.f[o].px, s.f[o].py, dir)) {
                    damage(c, s, o, c.R->slam_dmg, i);
                    int until = tick + c.R->slam_stun;
                    s.f[o].st_end = (short)(s.f[o].st == ST_IDLE ? until : imax_((int)s.f[o].st_end, until));
                    s.f[o].st = ST_STUNNED;
                    break;
                }
                int nx = s.f[o].px + DXS[dir], ny = s.f[o].py + DYS[dir];
                if (s.f[i].px == nx && s.f[i].py == ny) {
                    damage(c, s, o, c.R->coll_dmg, i);
                    // (a weapon does not hurt its owner)
                    break;
                }
                s.f[o].px = (uchar)nx;
                s.f[o].py = (uchar)ny;
                if (s.f[o].hp > 0) {
                    int pi = stocked_pad(c, s, nx, ny);
                    if (pi >= 0) {
                        int until = take_pad(c, s, pi, o, tick);
                        if (until >= 0) later[o] = imax_(later[o], until);
                    }
                }
            }
        }
        for (int i = 0; i < 2; i++) {
            if (later[i] >= 0) grant_power(s, i, later[i]);
        }
    }
    for (int i = 0; i < 2; i++) {
        int ai = t[i].atk;
        if (ai < 0) continue;
        if (c.R->ak[ai] == AK_AREA) {
            if (s.n_area >= GAREAS) {
                s.flags |= F_AREAS;
                continue;
            }
            thread GArea& b = s.a[s.n_area++];
            b.owner = (uchar)i;
            b.attack = (uchar)ai;
            b.px = (uchar)t[i].tx;
            b.py = (uchar)t[i].ty;
            b.launched = (short)tick;
            b.explodes = (short)(tick + c.R->afuse[ai]);
        } else if (c.R->ak[ai] == AK_PROJ) {
            if (s.n_shot >= GSHOTS) {
                s.flags |= F_SHOTS;
                continue;
            }
            if (iabs_(aimx[i]) > REACHN || iabs_(aimy[i]) > REACHN) {
                s.flags |= F_DIR;
                continue;
            }
            // knockback moves where the shot starts, not its direction
            thread GShot& p = s.s[s.n_shot++];
            p.meta = (uchar)(i | (c.R->abounce[ai] << 1) | (ai << 3));
            p.k = 0;
            p.px = p.ox = s.f[i].px;
            p.py = p.oy = s.f[i].py;
            p.dir = (ushort)((aimy[i] + REACHN) * DIRW + aimx[i] + REACHN);
        }
    }

    // shots, in the order they were fired
    if (s.n_shot > 0) {
        int n = s.n_shot, kept = 0;
        for (int j = 0; j < n; j++) {
            GShot p = s.s[j];
            int o = 1 - (p.meta & 1), ai = (p.meta >> 3) & 7;
            if (p.k >= c.R->kmax) {
                s.flags |= F_DIR;
                continue;
            }
            device const GSweep& w = c.sweeps[(int)p.dir * c.R->kmax + p.k];
            int lx = p.px, ly = p.py;
            bool flies = true;
            for (int k = 0; k < w.n; k++) {
                int tx = p.ox + w.t[2 * k], ty = p.oy + w.t[2 * k + 1];
                if (is_wall(c, tx, ty)) {
                    int wx = tx - lx, wy = ty - ly;
                    if ((p.meta & 6) != 0 && iabs_(wx) + iabs_(wy) == 1) {
                        p.dir = (ushort)dir_flip(p.dir, wx != 0, wy != 0);
                        p.px = p.ox = (uchar)lx;
                        p.py = p.oy = (uchar)ly;
                        p.k = 0;
                        p.meta = (uchar)(p.meta - 2);
                        s.s[kept++] = p;
                    }
                    flies = false;
                    break;
                }
                if (!invuln[o] && s.f[o].px == tx && s.f[o].py == ty) {
                    damage(c, s, o, hit_damage(c.R->ad[ai], c.R->armor), 1 - o);
                    flies = false;
                    break;
                }
                lx = tx;
                ly = ty;
            }
            if (!flies) continue;
            p.px = (uchar)(p.ox + w.ex);
            p.py = (uchar)(p.oy + w.ey);
            p.k = (uchar)(p.k + 1);
            s.s[kept++] = p;
        }
        s.n_shot = (uchar)kept;
    }
    // blasts
    if (s.n_area > 0) {
        int n = s.n_area, kept = 0;
        for (int j = 0; j < n; j++) {
            GArea b = s.a[j];
            if (b.explodes == tick) {
                int o = 1 - b.owner;
                if (!invuln[o] && in_blast(c, b.px, b.py, c.R->aradius[b.attack], s.f[o].px, s.f[o].py)) damage(c, s, o, hit_damage(c.R->ad[b.attack], c.R->armor), b.owner);
            }
        }
        for (int j = 0; j < n; j++) {
            GArea b = s.a[j];
            if (b.explodes > tick) s.a[kept++] = b;
        }
        s.n_area = (uchar)kept;
    }
    // the zone
    for (int i = 0; i < 2; i++) {
        if (cheb(s.f[i].px, s.f[i].py, c.R->cx, c.R->cy) > s.zone) {
            int amount = c.R->z_dbase + c.R->z_dstep * (s.f[i].outside / c.R->z_dticks);
            s.f[i].outside = (short)(s.f[i].outside + 1);
            damage(c, s, i, amount, -1);
        } else {
            s.f[i].outside = 0;
        }
    }
    s.zone = (uchar)zone_at(c, tick);
    // deaths and timers
    bool alive[2];
    for (int i = 0; i < 2; i++) {
        thread GF& f = s.f[i];
        alive[i] = f.hp > 0;
        if (!alive[i]) {
            f.st = ST_DEAD;
            continue;
        }
        f.cd_move = (uchar)imax_((int)f.cd_move - 1, 0);
        f.cd_dash = (uchar)imax_((int)f.cd_dash - 1, 0);
        for (int k = 0; k < GATK; k++) f.cd_atk[k] = (uchar)imax_((int)f.cd_atk[k] - 1, 0);
        if ((f.st == ST_RECOVERING || f.st == ST_STUNNED) && f.st_end <= tick) f.st = ST_IDLE;
        if (f.st == ST_DASHING) {
            f.st = c.R->dash_rec > 0 ? ST_RECOVERING : ST_IDLE;
            if (c.R->dash_rec > 0) f.st_end = (short)(tick + c.R->dash_rec);
        }
        if (f.power != NO_POWER && f.power <= tick) f.power = NO_POWER;
    }
    for (int i = 0; i < c.R->n_pads; i++) {
        if (((s.avail >> i) & 1) == 0 && s.respawn[i] <= tick + 1) s.avail = (uchar)(s.avail | (1 << i));
    }
    if (alive[0] != alive[1]) {
        s.result = alive[0] ? 1 : 2;
    } else if (!alive[0]) {
        s.result = 3;
    } else if (tick + 1 >= c.R->max_ticks) {
        int a = s.f[0].hp, b = s.f[1].hp;
        if (a == b) {
            a = s.f[0].dealt;
            b = s.f[1].dealt;
        }
        s.result = a == b ? 3 : (a > b ? 1 : 2);
    }
    s.tick = (short)(tick + 1);
}

// A position's name: positions that go on alike, turn for turn, and look alike to the network have the same one. What no
// longer counts is left out: places of shots and blasts that are not in use, the end of a state that is over, the time a pad
// that is stocked came back.
struct GName {
    uint a, b;
};
inline void name_more(thread GName& k, uint x) {
    k.a = (k.a ^ x) * 0x9e3779b1u;
    k.a ^= k.a >> 15;
    k.b = (k.b + x) * 0x85ebca77u;
    k.b = (k.b << 13 | k.b >> 19) ^ (k.b >> 7);
}
inline GName name_of(thread const GPos& s) {
    GName k = {0x243f6a88u, 0x13198a2eu};
    name_more(k, (uint)(ushort)s.tick | (uint)s.zone << 16 | (uint)s.avail << 24);
    name_more(k, (uint)s.n_shot | (uint)s.n_area << 8);
    for (int i = 0; i < GPADS; i += 2) {
        uint x = (s.avail >> i & 1) != 0 ? 0u : (uint)(ushort)s.respawn[i], y = (s.avail >> (i + 1) & 1) != 0 ? 0u : (uint)(ushort)s.respawn[i + 1];
        name_more(k, x | y << 16);
    }
    for (int i = 0; i < 2; i++) {
        thread const GF& f = s.f[i];
        name_more(k, (uint)f.px | (uint)f.py << 8 | (uint)f.hp << 16 | (uint)f.st << 24);
        name_more(k, (f.st == ST_IDLE ? 0u : (uint)(ushort)f.st_end) | (uint)(ushort)f.outside << 16);
        name_more(k, (uint)(ushort)f.power | (uint)f.dealt << 16);
        name_more(k, (uint)f.cd_move | (uint)f.cd_dash << 8 | (uint)f.cd_atk[0] << 16 | (uint)f.cd_atk[1] << 24);
        name_more(k, (uint)f.cd_atk[2]);
    }
    for (int j = 0; j < s.n_shot; j++) {
        thread const GShot& p = s.s[j];
        name_more(k, (uint)p.meta | (uint)p.k << 8 | (uint)p.px << 16 | (uint)p.py << 24);
        name_more(k, (uint)p.ox | (uint)p.oy << 8 | (uint)p.dir << 16);
    }
    for (int j = 0; j < s.n_area; j++) {
        thread const GArea& b = s.a[j];
        name_more(k, (uint)b.owner | (uint)b.attack << 8 | (uint)b.px << 16 | (uint)b.py << 24);
        name_more(k, (uint)(ushort)b.launched | (uint)(ushort)b.explodes << 16);
    }
    k.a ^= k.b >> 16;
    k.b ^= k.a << 7;
    return k;
}

// ---------------------------------------------------------------- the network's inputs (pvnet.rs `encode`)

#define FS_ 27
#define N_OPP_ 169
#define TH_ 128            /* 81 + 1 + 4 + 8 + 1 + 7 + 25, and one never used */
#define THN (81 + 1 + 4 + 8 + 1 + 7 + 25)
#define B_OPP_ (2 * FS_)
#define B_OFF_ (B_OPP_ + N_OPP_)
#define B_DIST_ (B_OFF_ + 2)
#define B_SEE_ (B_DIST_ + 13)
#define B_SIDE_ (B_SEE_ + 1)
#define B_WALL_ (B_SIDE_ + 9)
#define B_WALL_T_ (B_WALL_ + 49)
#define B_THREAT_ (B_WALL_T_ + 25)
#define B_PADS_ (B_THREAT_ + 2 * THN)
#define B_CTX_ (B_PADS_ + 32)
#define B_RING_ (B_CTX_ + 3)
#define B_SOON_ (B_RING_ + 24)

struct Out {
    device ushort* idx;
    device float* val;
    int n;
};
inline void put(thread Out& o, int i, float v) {
    if (v != 0.0f && o.n < CAPIN) {
        o.idx[o.n] = (ushort)i;
        o.val[o.n] = v;
        o.n++;
    }
}
inline void on(thread Out& o, int i) { put(o, i, 1.0f); }

inline void fighter_inputs(thread const World& c, thread const GPos& s, int x, int b, thread Out& o) {
    thread const GF& f = s.f[x];
    put(o, b, (float)f.hp / (float)c.R->max_hp);
    int buff = f.power == NO_POWER ? 0 : imax_((int)f.power - s.tick, 0);
    put(o, b + 1, (float)buff / 50.0f);
    if (buff > 0) on(o, b + 2);
    if (f.st == ST_IDLE) on(o, b + 3);
    if (f.st == ST_STUNNED) on(o, b + 4);
    if (f.st == ST_RECOVERING || f.st == ST_DASHING) on(o, b + 5);
    if (f.st != ST_IDLE) put(o, b + 6, (float)iclamp_((int)f.st_end - s.tick, 0, 12) / 12.0f);
    on(o, b + 7 + imin_((int)f.cd_move, 4));
    put(o, b + 12, (float)imin_((int)f.cd_dash, 12) / 12.0f);
    if (f.cd_dash == 0) on(o, b + 13);
    if (f.cd_dash > 0 && f.cd_dash <= 2) on(o, b + 14);
    for (int want = 0; want < 3; want++) {
        int ai = c.R->kind_of[want];
        if (ai < 0) continue;
        int cd = f.cd_atk[ai], m = imax_(c.R->acd[ai], 1);
        put(o, b + 15 + want, (float)imin_(cd, m) / (float)m);
        if (cd == 0) on(o, b + 18 + want);
        if (cd > 0 && cd <= 2) on(o, b + 21 + want);
    }
    int far = cheb(f.px, f.py, c.R->cx, c.R->cy);
    if (!c.sums) put(o, b + 24, (float)imin_(far, 15) / 15.0f);
    if (far > s.zone) on(o, b + 25);
    put(o, b + 26, (float)iclamp_((int)s.zone - far, -5, 10) / 10.0f);
}

inline int round_div(int a, int b) {
    int q = a / b, r = a - q * b;
    return 2 * iabs_(r) >= b ? q + isign_(a) : q;
}

// what fighter `a` has on its way to the fighter standing at (vx, vy)
inline void threat_inputs(thread const World& c, thread const GPos& s, int a, int vx, int vy, int b, thread Out& o) {
    int soonest = 99, near_d = 999, near_dir = -1;
    uint seen[3] = {0, 0, 0};
    for (int k = 0; k < s.n_shot; k++) {
        thread const GShot& p = s.s[k];
        if ((p.meta & 1) != a) continue;
        int dx = (int)p.px - vx, dy = (int)p.py - vy;
        if (iabs_(dx) <= 4 && iabs_(dy) <= 4) {
            int cell = (dy + 4) * 9 + dx + 4;
            if (((seen[cell >> 5] >> (cell & 31)) & 1) == 0) {
                seen[cell >> 5] |= 1u << (cell & 31);
                on(o, b + cell);
            }
        }
        int d = imax_(iabs_(dx), iabs_(dy));
        int lx = c.dirs[p.dir].dx, ly = c.dirs[p.dir].dy;
        if (d < near_d) {
            near_d = d;
            near_dir = octant(lx, ly);
        }
        // on course: its line passes within half a tile of the fighter, ahead of it. In whole numbers: `along` and `off`
        // are both over the length of (lx, ly), so their squares are compared.
        int per = c.R->aspeed[(p.meta >> 3) & 7] * 1000, major = imax_(iabs_(lx), iabs_(ly));
        int ex = p.ox * 1000 + round_div(lx * (int)p.k * per, major), ey = p.oy * 1000 + round_div(ly * (int)p.k * per, major);
        long rx = vx * 1000 - ex, ry = vy * 1000 - ey;
        long along = rx * lx + ry * ly, off = rx * ly - ry * lx, len2 = (long)lx * lx + (long)ly * ly;
        if (along >= 0 && off * off < 250000L * len2) {
            int ticks = 1;
            while (ticks < 4 && along * along > (long)per * per * ticks * ticks * len2) ticks++;
            soonest = imin_(soonest, ticks);
        }
    }
    int at = b + 81;
    if (soonest < 99) {
        on(o, at);
        on(o, at + soonest);
    }
    at += 5;
    if (near_dir >= 0) on(o, at + ((near_dir + 6) & 7));
    at += 8;
    int fuse = 99, bd = 999, bx = 0, by = 0;
    for (int k = 0; k < s.n_area; k++) {
        thread const GArea& r = s.a[k];
        if (r.owner != a) continue;
        if (in_blast(c, r.px, r.py, c.R->aradius[r.attack], vx, vy)) fuse = imin_(fuse, iclamp_((int)r.explodes - s.tick, 0, 6));
        int d = cheb(r.px, r.py, vx, vy);
        if (d < bd) {
            bd = d;
            bx = (int)r.px - vx;
            by = (int)r.py - vy;
        }
    }
    if (fuse < 99) {
        on(o, at);
        on(o, at + 1 + fuse);
    }
    at += 8;
    if (bd <= 2) on(o, at + (by + 2) * 5 + bx + 2);
}

// The board as fighter `x` stands in it; returns how many inputs are not zero.
// `c.sums`: the inputs that hang on one fighter's tile alone, or on the way from one to the other alone, are not listed one by
// one; three inputs past the network's own stand for them (`Tables::rows` has the weights of each such group added up).
inline int encode(thread const World& c, thread const GPos& s, int x, device ushort* idx, device float* val) {
    Out o;
    o.idx = idx;
    o.val = val;
    o.n = 0;
    thread const GF& f = s.f[x];
    thread const GF& q = s.f[1 - x];
    fighter_inputs(c, s, x, 0, o);
    fighter_inputs(c, s, 1 - x, FS_, o);
    int dx = (int)q.px - f.px, dy = (int)q.py - f.py;
    if (c.sums) {
        if (sees(c, f.px, f.py, q.px, q.py)) on(o, B_SEE_);
        int w = c.R->w, h = c.R->h;
        on(o, NET_IN + f.py * w + f.px);
        on(o, NET_IN + w * h + q.py * w + q.px);
        on(o, NET_IN + 2 * w * h + (dy + h - 1) * (2 * w - 1) + dx + w - 1);
    } else {
        if (iabs_(dx) <= 6 && iabs_(dy) <= 6) on(o, B_OPP_ + (dy + 6) * 13 + dx + 6);
        put(o, B_OFF_, (float)dx / 20.0f);
        put(o, B_OFF_ + 1, (float)dy / 20.0f);
        int d = imax_(iabs_(dx), iabs_(dy));
        if (d >= 1) on(o, B_DIST_ + imin_(d, 13) - 1);
        if (sees(c, f.px, f.py, q.px, q.py)) on(o, B_SEE_);
        on(o, B_SIDE_ + isign_(dx) + 1);
        on(o, B_SIDE_ + 3 + isign_(dy) + 1);
        on(o, B_SIDE_ + 6 + isign_(iabs_(dx) - iabs_(dy)) + 1);
    }
    ulong mine = c.sums ? 0 : c.near7[f.py * c.R->w + f.px], around = c.sums ? 0 : c.near7[q.py * c.R->w + q.px];
    if (mine != 0) {
        for (int k = 0; k < 49; k++) {
            if ((mine >> k) & 1) on(o, B_WALL_ + k);
        }
    }
    if (around != 0) {
        for (int k = 0; k < 25; k++) {
            if ((around >> ((k / 5 + 1) * 7 + 1 + k % 5)) & 1) on(o, B_WALL_T_ + k);
        }
    }
    threat_inputs(c, s, 1 - x, f.px, f.py, B_THREAT_, o);
    threat_inputs(c, s, x, q.px, q.py, B_THREAT_ + THN, o);
    for (int i = 0; i < c.R->n_pads; i++) {
        int b = B_PADS_ + 8 * i, px = c.R->pad_x[i], py = c.R->pad_y[i];
        bool out = ((s.avail >> i) & 1) != 0;
        if (!c.sums) {
            put(o, b, (float)(px - f.px) / (float)c.R->w);
            put(o, b + 1, (float)(py - f.py) / (float)c.R->h);
        }
        if (!out) put(o, b + 2, (float)iclamp_((int)s.respawn[i] - s.tick, 0, 200) / 200.0f);
        if (!c.sums) put(o, b + 3, c.R->pad_kind[i] == 1 ? 1.0f : -1.0f);
        if (out) on(o, b + 4);
        int m = cheb(px, py, f.px, f.py), t = cheb(px, py, q.px, q.py);
        if (!c.sums) {
            put(o, b + 5, (float)imin_(m, 20) / 20.0f);
            put(o, b + 6, (float)imin_(t, 20) / 20.0f);
        }
        if (m < t) on(o, b + 7);
    }
    put(o, B_CTX_, (float)s.tick / 600.0f);
    put(o, B_CTX_ + 1, (float)iclamp_((int)s.zone, 0, 15) / 15.0f);
    if (!c.sums) on(o, B_CTX_ + 2);
    if (around != 0) {
        // the outer ring of the 7 x 7, row by row
        int at = 0;
        for (int k = 0; k < 49; k++) {
            int r = k / 7, l = k % 7;
            if (r > 0 && r < 6 && l > 0 && l < 6) continue;
            if ((around >> k) & 1) on(o, B_RING_ + at);
            at++;
        }
    }
    for (int i = 0; i < c.R->n_pads; i++) {
        if ((s.avail >> i) & 1) continue;
        int left = imax_((int)s.respawn[i] - s.tick, 0);
        put(o, B_SOON_ + 2 * i, (float)imax_(10 - left, 0) / 10.0f);
        put(o, B_SOON_ + 2 * i + 1, (float)imax_(40 - left, 0) / 40.0f);
    }
    return o.n;
}

// ---------------------------------------------------------------- turn lists (pvnet.rs `turns_full`, pvsearch.rs `lists_at`)

inline int kind_of_turn(uint code) {
    int mv = (int)(code & 15) - 2, dash = (int)((code >> 4) & 15) - 2;
    int m = dash >= 0 ? 9 + dash : (mv >= 0 ? 1 + mv : 0);
    uint a = code >> 8;
    return m * 4 + ((a & 7) >= 2 ? 1 + imin_((int)((a >> 3) & 7), 2) : 0);
}

// the shot from (x, y) that reaches (tx, ty) past a corner, or off a wall: 0 none
inline uint corner_shot(thread const World& c, int gun, int x, int y, int tx, int ty, int corner) {
    if (x == tx && y == ty) return 0;
    int i = 2 * ((y * c.R->w + x) * c.R->w * c.R->h + ty * c.R->w + tx);
    int dx = c.reach[i], dy = c.reach[i + 1];
    if (dx != 0 || dy != 0) return dx * (ty - y) == dy * (tx - x) ? code_attack(gun, tx, ty) : code_attack(gun, x + dx, y + dy);
    if (corner > 1 && c.R->abounce[gun] > 0 && c.R->aspeed[gun] == 2) {
        dx = c.bounce[i];
        dy = c.bounce[i + 1];
        if (dx != 0 || dy != 0) return code_attack(gun, x + dx, y + dy);
    }
    return 0;
}

// The turns fighter `x` may take, one way of moving at a time (`m`: 0 stays, 1 to 8 a step, 9 to 16 a dash), so that every way
// can have a thread of its own. `f` is that fighter, `o` the other one. Returns how many, at most MOVE_TURNS, in the engine's order.
#define MOVES 17
#define MOVE_TURNS 9
inline int turns_of(thread const World& c, thread const GF& f, thread const GF& o, int x, constant GAims& aim, int m, thread uint* out) {
    if (f.st != ST_IDLE) {
        out[0] = 0;
        return m == 0 ? 1 : 0;
    }
    uint mv = 0;
    int fx = f.px, fy = f.py;
    bool dash = m > 8;
    if (dash) {
        if (f.cd_dash != 0) return 0;
        mv = (uint)(m - 7) << 4;
    } else if (m > 0) {
        if (f.cd_move != 0) return 0;
        fx += DXS[m - 1];
        fy += DYS[m - 1];
        if (step_blocked(c, f.px, f.py, m - 1) || (fx == o.px && fy == o.py)) return 0;
        mv = (uint)(m + 1);
    }
    bool sight = sees(c, f.px, f.py, o.px, o.py);
    int tx[3], ty[3], nt = 0;
    if (sight) {
        tx[0] = o.px;
        ty[0] = o.py;
        nt = 1;
    } else {
        for (int k = 0; k < aim.n[x]; k++) {
            int ax = aim.x[x][k], ay = aim.y[x][k];
            bool had = ax == f.px && ay == f.py;
            for (int j = 0; j < nt; j++) had = had || (tx[j] == ax && ty[j] == ay);
            if (!had) {
                tx[nt] = ax;
                ty[nt] = ay;
                nt++;
            }
        }
    }
    int d = cheb(f.px, f.py, o.px, o.py);
    int gun = c.R->kind_of[0], ice = c.R->kind_of[1], ring = c.R->kind_of[2];
    int corner = aim.corner[x];
    int n = 0;
    out[n++] = mv;
    if (gun >= 0 && f.cd_atk[gun] == 0) {
        for (int k = 0; k < nt; k++) out[n++] = mv | code_attack(gun, tx[k], ty[k]);
        if (corner > 0 && !dash && !sight && cheb(fx, fy, o.px, o.py) <= c.R->sight) {
            uint a = corner_shot(c, gun, fx, fy, o.px, o.py, corner);
            bool had = a == 0;
            for (int k = 0; k < nt; k++) had = had || a == code_attack(gun, tx[k], ty[k]);
            if (!had) out[n++] = mv | a;
        }
    }
    if (ring >= 0 && f.cd_atk[ring] == 0 && (d <= 3 || (dash && d <= 3 + c.R->dash_dist))) out[n++] = mv | code_burst(ring);
    if (ice >= 0 && f.cd_atk[ice] == 0) {
        for (int k = 0; k < nt; k++) {
            if (cheb(f.px, f.py, tx[k], ty[k]) <= c.R->arange[ice]) out[n++] = mv | code_attack(ice, tx[k], ty[k]);
        }
    }
    return n;
}
// all of them, one way of moving after another
inline int turns(thread const World& c, thread const GPos& s, int x, constant GAims& aim, thread uint* out) {
    GF f = s.f[x], o = s.f[1 - x];
    int n = 0;
    for (int m = 0; m < MOVES; m++) n += turns_of(c, f, o, x, aim, m, out + n);
    return n;
}

// the network's shares of the turns `code[0..n]` (`even` of them spread evenly), and the turns put in order of their share,
// the largest first (turns with the same share stay in the engine's order)
inline void shares(device const float* logits, float even, int n, thread uint* code, thread float* prior) {
    float top = -1e30f;
    uchar same[KINDS];
    for (int k = 0; k < KINDS; k++) same[k] = 0;
    for (int i = 0; i < n; i++) same[kind_of_turn(code[i])]++;
    for (int i = 0; i < n; i++) {
        int k = kind_of_turn(code[i]);
        prior[i] = logits[k] - (same[k] > 1 ? log((float)same[k]) : 0.0f);
        if (prior[i] > top) top = prior[i];
    }
    float total = 0.0f;
    for (int i = 0; i < n; i++) {
        prior[i] = exp(prior[i] - top);
        total += prior[i];
    }
    float flat = 1.0f / (float)n, scale = total > 1e-9f ? total : 1e-9f;
    for (int i = 0; i < n; i++) {
        float p = (1.0f - even) * prior[i] / scale + even * flat;
        uint t = code[i];
        int j = i;
        while (j > 0 && prior[j - 1] < p) {
            prior[j] = prior[j - 1];
            code[j] = code[j - 1];
            j--;
        }
        prior[j] = p;
        code[j] = t;
    }
}
