#include <metal_stdlib>
#include <metal_tensor>
#include <MetalPerformancePrimitives/MetalPerformancePrimitives.h>
using namespace metal;
#define H1 512
#define H2 256
#define OUT 72
#define NV 4096
#define ROWS 700
#define KNOWN 16384
#define SALT 1
#define NAMES 0
#define SIDE 0
#define LEN 0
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
inline uint ctz(uint v) { return (uint)__builtin_ctz(v); }
template <class T> inline T as_type(float v) { T x; memcpy(&x, &v, 4); return x; }
#else
typedef char schar;
#endif
// The GPU's part is short in arithmetic and long in waiting: a position is a thread, and a thread that reads one thing after
// another waits for each. So what it needs is read together, as early as it is known, and stands in registers from then on: an
// array is only one when every index is a number once the loops are written out (`EACH`), else it is memory too.
#ifdef __clang__
#define EACH _Pragma("clang loop unroll(full)")
#else
#define EACH
#endif

#define GPADS 4
#define GSHOTS 8
#define GAREAS 2
#define GATK 3
#define SWT 6          /* tiles in one tick of a shot's flight */
#define LOSR 8
#define LOSS 17
#define REACHN 30      /* directions up to 30 tiles off a side have a number of their own */
#define DIRW 64        /* (a power of two: both sides are read out of the number without a division) */
#define DIR_EXTRA (DIRW * DIRW)
#define TURNS_MAX 160  /* room for the turns of one list: at most 10 for staying and each step, 8 for each dash, and a few */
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

// one tick of a shot's flight, all from the tile it is on before. A tile, never more than 2 away, is 6 bits: 8 * (dy + 3) + dx + 3
struct GSweep {
    uint a;         // the first five tiles it sweeps, in order
    uint b;         // the sixth; from bit 6 how many (3 bits); from 9 the tile it ends on; from 15 two bits a tile: 1 it is a step
                    // along x from the one before, 2 along y, 0 neither (a wall there does not throw the shot back)
    ushort fx, fy;  // the way flown before this tick, in thousandths of a tile, without its sign
};
struct GDir {
    int near;       // a line passes within half a tile of a point that is up to this far off, times the length of (dx, dy)
    int far[3];     // more than one, two and three ticks away: farther along than this, times the same length
    short dx, dy;
    int octant;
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
    device const uint* free;      // w * h, 4 bits a direction: how many steps can be taken before one is blocked, at most 15; then
                                  // w * h, 4 bits a tile round it: how many of the nine a blast there takes in (`MapData::blasts_round`)
    device const uchar* los;      // w * h * 17 * 17
    device const ulong* near7;    // w * h, the 7 x 7 walls around
    device const GSweep* sweeps;  // direction * kmax
    device const GDir* dirs;
    device const schar* reach;    // from * to * 2
    device const schar* bounce;
    bool sums;                    // how `encode` lists what hangs on tiles alone
};

// (0, 1, 1, 1, 0, -1, -1, -1 and -1, -1, 0, 1, 1, 1, 0, -1)
inline int dxs(int dir) { return (int)((0x01a9u >> (2 * dir)) & 3) - 1; }
inline int dys(int dir) { return (int)((0x1a90u >> (2 * dir)) & 3) - 1; }

inline int iabs_(int a) { return a < 0 ? -a : a; }
inline int imin_(int a, int b) { return a < b ? a : b; }
inline int imax_(int a, int b) { return a > b ? a : b; }
inline int iclamp_(int v, int lo, int hi) { return imax_(lo, imin_(hi, v)); }
inline int isign_(int a) { return a > 0 ? 1 : (a < 0 ? -1 : 0); }
inline int cheb(int ax, int ay, int bx, int by) { return imax_(iabs_(ax - bx), iabs_(ay - by)); }

// ---------------------------------------------------------------- the map

inline bool in_bounds(thread const World& c, int x, int y) { return x >= 0 && y >= 0 && x < c.R->w && y < c.R->h; }
// (a fighter always stands on the board)
inline uint free_steps(thread const World& c, int x, int y) { return c.free[y * c.R->w + x]; }
inline bool step_blocked(thread const World& c, int x, int y, int dir) { return ((free_steps(c, x, y) >> (4 * dir)) & 15) == 0; }
// whether (bx, by) is at most `within` tiles from (ax, ay), a tile of the board, and in sight from there. (`within`: 8 at most. The
// table is looked at whatever they are: a load that hangs on nothing goes out together with others)
inline bool sees(thread const World& c, int ax, int ay, int bx, int by, int within) {
    int dx = bx - ax, dy = by - ay;
    bool near = imax_(iabs_(dx), iabs_(dy)) <= within;
    return c.los[near ? (ay * c.R->w + ax) * LOSS * LOSS + (dy + LOSR) * LOSS + dx + LOSR : 0] != 0 && near;
}

inline int octant(int dx, int dy) {
    if (dx == 0 && dy == 0) return -1;
    // (in floats this is exact for anything on a board)
    float ax = (float)iabs_(dx), ay = (float)iabs_(dy);
    if (ay < ax * 0.41421356f) return dx > 0 ? 2 : 6;
    if (ax < ay * 0.41421356f) return dy > 0 ? 4 : 0;
    if (dx > 0) return dy > 0 ? 3 : 1;
    return dy > 0 ? 5 : 7;
}

// ---------------------------------------------------------------- one tick

inline uint dir_flip(uint id, bool x, bool y) {
    if (id >= DIR_EXTRA) return id ^ ((x ? 1u : 0u) | (y ? 2u : 0u));
    uint dx = id & (DIRW - 1), dy = id / DIRW;
    return (y ? 2 * REACHN - dy : dy) * DIRW + (x ? 2 * REACHN - dx : dx);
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

// (a position lies on whole words: 0 and 1 the tick to the flags, 2 and 3 the pads, 4 to 12 the fighters, from 13 the shots, from
// 29 the blasts)
#define W_SHOTS 13
#define W_AREAS 29
#ifdef __METAL_VERSION__
inline uint word(device const GPos& s, int i) { return ((device const uint*)&s)[i]; }
inline void set_word(device GPos& s, int i, uint v) { ((device uint*)&s)[i] = v; }
#else
inline uint word(const GPos& s, int i) { uint v; memcpy(&v, (const char*)&s + 4 * i, 4); return v; }
inline void set_word(GPos& s, int i, uint v) { memcpy((char*)&s + 4 * i, &v, 4); }
#endif
// (a tile 3 around another as 6 bits: `GSweep`)
inline int way_x(uint tile) { return (int)(tile & 7) - 3; }
inline int way_y(uint tile) { return (int)(tile >> 3) - 3; }
inline uint cooldowns(thread const GF& f) { return (uint)f.cd_atk[0] | (uint)f.cd_atk[1] << 8 | (uint)f.cd_atk[2] << 16; }
inline int cooldown(uint all, int attack) { return (int)((all >> (8 * attack)) & 255); }

inline void hurt(thread const World& c, thread GF& target, thread GF& by, int amount) {
    if (by.power != NO_POWER) amount = amount * c.R->power_num / c.R->power_den;
    int dealt = imin_((int)target.hp, amount);
    target.hp = (uchar)(target.hp - dealt);
    by.dealt = (ushort)(by.dealt + dealt);
}
// the stocked pad at a tile as a bit, 0 none
inline uint pad_at(thread const World& c, uint avail, int x, int y) {
    uint at = 0;
    EACH for (int p = 0; p < GPADS; p++) at |= (p < c.R->n_pads && c.R->pad_x[p] == x && c.R->pad_y[p] == y ? 1u : 0u) << p;
    return at & avail;
}
// a fighter takes these pads; returns the last tick of the power they give, -1 none
inline int take(thread const World& c, uint pads, thread GF& f, thread short* respawn, int tick) {
    int until = -1;
    EACH for (int p = 0; p < GPADS; p++) {
        if (((pads >> p) & 1) == 0) continue;
        bool power = c.R->pad_kind[p] != 0;
        respawn[p] = (short)(tick + (power ? c.R->power_respawn : c.R->health_respawn));
        if (power) until = tick + c.R->power_dur - 1;
        else f.hp = (uchar)imin_(c.R->max_hp, (int)f.hp + c.R->health_amount);
    }
    return until;
}
inline void grant(thread GF& f, int until) { f.power = (short)imax_((int)f.power, until); }
inline void pads_underfoot(thread const World& c, thread GF* f, thread uint& avail, thread short* respawn, int tick) {
    EACH for (int i = 0; i < 2; i++) {
        uint got = pad_at(c, avail, f[i].px, f[i].py);
        avail &= ~got;
        grant(f[i], take(c, got, f[i], respawn, tick));
    }
}
// `to`: `from` one tick on, with the turns of both fighters (every turn as the turn lists make them); another place than `from`.
// Memory is read in six rounds: the position; the steps free from both tiles; what is thrown and who walks slowed; the steps
// free for a push; the shots' flights and walls; who a blast reaches.
inline uint step(thread const World& c, device const GPos& from, device GPos& to, uint c0, uint c1) {
    int tick = from.tick, zone = from.zone, n_shot = from.n_shot, n_area = from.n_area, result = from.result;
    uint avail = from.avail, flags = from.flags;
    short respawn[GPADS];
    EACH for (int p = 0; p < GPADS; p++) respawn[p] = from.respawn[p];
    GF f[2];
    f[0] = from.f[0];
    f[1] = from.f[1];
    uint sa[GSHOTS], sb[GSHOTS], ba[GAREAS], bb[GAREAS];
    EACH for (int j = 0; j < GSHOTS; j++) {
        sa[j] = word(from, W_SHOTS + 2 * j);
        sb[j] = word(from, W_SHOTS + 2 * j + 1);
    }
    EACH for (int j = 0; j < GAREAS; j++) {
        ba[j] = word(from, W_AREAS + 2 * j);
        bb[j] = word(from, W_AREAS + 2 * j + 1);
    }
    int gun = c.R->kind_of[0], ice = c.R->kind_of[1], ring = c.R->kind_of[2];
    int ice_radius = ice < 0 ? 0 : c.R->aradius[ice], ice_slow = ice < 0 ? 0 : c.R->aslow[ice];

    // what each may do
    GTurn t[2];
    t[0] = decode(c0);
    t[1] = decode(c1);
    bool invuln[2] = {false, false};
    uint free[2];
    EACH for (int i = 0; i < 2; i++) free[i] = free_steps(c, f[i].px, f[i].py);
    EACH for (int i = 0; i < 2; i++) {
        if (f[i].st != ST_IDLE) t[i].mv = t[i].dash = t[i].atk = -1;
        if (t[i].mv >= 0 && (f[i].cd_move > 0 || ((free[i] >> (4 * t[i].mv)) & 15) == 0)) t[i].mv = -1;
        if (t[i].dash >= 0 && f[i].cd_dash > 0) t[i].dash = -1;
        if (t[i].atk >= 0 && cooldown(cooldowns(f[i]), t[i].atk) > 0) t[i].atk = -1;
    }
    pads_underfoot(c, f, avail, respawn, tick);

    // dashes, a tile at a time
    if (t[0].dash >= 0 || t[1].dash >= 0) {
        uint claim[2] = {0, 0};
        bool active[2];
        int dx[2], dy[2], far[2];
        EACH for (int i = 0; i < 2; i++) {
            active[i] = invuln[i] = t[i].dash >= 0;
            int dir = imax_(t[i].dash, 0);
            dx[i] = dxs(dir);
            dy[i] = dys(dir);
            far[i] = (int)((free[i] >> (4 * dir)) & 15);
            if (active[i]) {
                f[i].st = ST_DASHING;
                f[i].cd_dash = (uchar)c.R->dash_cd;
            }
        }
        for (int k = 0; k < c.R->dash_dist && (active[0] || active[1]); k++) {
            int tx[2], ty[2];
            EACH for (int i = 0; i < 2; i++) {
                active[i] = active[i] && k < far[i];
                tx[i] = active[i] ? f[i].px + dx[i] : -9;
                ty[i] = active[i] ? f[i].py + dy[i] : -9;
            }
            int ok = resolve(active[0], tx[0], ty[0], active[1], tx[1], ty[1], f[0].px, f[0].py, f[1].px, f[1].py);
            EACH for (int i = 0; i < 2; i++) {
                active[i] = active[i] && ((ok >> i) & 1) != 0;
                if (!active[i]) continue;
                f[i].px = (uchar)tx[i];
                f[i].py = (uchar)ty[i];
                uint got = pad_at(c, avail, tx[i], ty[i]);
                avail &= ~got;
                claim[i] |= got;
            }
        }
        EACH for (int i = 0; i < 2; i++) grant(f[i], take(c, claim[i], f[i], respawn, tick));
    }

    // steps; an enemy's blast that has not gone off yet slows them
    {
        int slow[2] = {0, 0};
        EACH for (int j = 0; j < GAREAS; j++) {
            uint a = j < n_area ? ba[j] : 0u;
            int o = 1 - (int)(a & 1), launched = (short)(bb[j] & 0xffff), explodes = (short)(bb[j] >> 16);
            bool in = sees(c, (int)((a >> 16) & 255), (int)(a >> 24), o != 0 ? f[1].px : f[0].px, o != 0 ? f[1].py : f[0].py, ice_radius);
            if (j < n_area && in && tick > launched && tick <= explodes) {
                if (o == 0) slow[0] = ice_slow;
                else slow[1] = ice_slow;
            }
        }
        int tx[2], ty[2];
        EACH for (int i = 0; i < 2; i++) {
            bool goes = t[i].mv >= 0;
            int dir = imax_(t[i].mv, 0);
            if (goes) f[i].cd_move = (uchar)(c.R->move_cd + slow[i]);
            tx[i] = goes ? f[i].px + dxs(dir) : -9;
            ty[i] = goes ? f[i].py + dys(dir) : -9;
        }
        int ok = resolve(t[0].mv >= 0, tx[0], ty[0], t[1].mv >= 0, tx[1], ty[1], f[0].px, f[0].py, f[1].px, f[1].py);
        EACH for (int i = 0; i < 2; i++) {
            if (((ok >> i) & 1) == 0) continue;
            f[i].px = (uchar)tx[i];
            f[i].py = (uchar)ty[i];
        }
    }
    pads_underfoot(c, f, avail, respawn, tick);

    // attacks: judged from where the fighter ended its movement
    int aimx[2], aimy[2];
    EACH for (int i = 0; i < 2; i++) {
        int ai = t[i].atk;
        aimx[i] = t[i].tx - f[i].px;
        aimy[i] = t[i].ty - f[i].py;
        bool on = in_bounds(c, t[i].tx, t[i].ty), wall = c.walls[on ? t[i].ty * c.R->w + t[i].tx : 0] != 0 || !on;
        bool seen = sees(c, f[i].px, f[i].py, t[i].tx, t[i].ty, imin_(c.R->arange[imax_(ice, 0)], c.R->sight));
        if (ai >= 0 && ai == ice && (wall || !seen)) ai = -1;
        if (ai >= 0 && ai != ring && aimx[i] == 0 && aimy[i] == 0) ai = -1;
        t[i].atk = ai;
        EACH for (int k = 0; k < GATK; k++) {
            if (ai == k) f[i].cd_atk[k] = (uchar)c.R->acd[k];
        }
    }
    // bursts: every ring is fixed before any push moves anyone
    {
        bool hit[2];
        uint way[2];
        int later[2] = {-1, -1};
        EACH for (int i = 0; i < 2; i++) {
            hit[i] = ring >= 0 && t[i].atk == ring && !invuln[1 - i] && cheb(f[i].px, f[i].py, f[1 - i].px, f[1 - i].py) == 1;
            way[i] = free_steps(c, f[1 - i].px, f[1 - i].py);
        }
        EACH for (int i = 0; i < 2; i++) {
            if (!hit[i]) continue;
            thread GF& me = f[i];
            thread GF& it = f[1 - i];
            hurt(c, it, me, hit_damage(c.R->ad[ring], c.R->armor));
            int dir = octant((int)it.px - me.px, (int)it.py - me.py);
            if (dir < 0) continue;
            int far = (int)((way[i] >> (4 * dir)) & 15), dx = dxs(dir), dy = dys(dir);
            for (int k = 0; k < c.R->apush[ring]; k++) {
                if (k >= far) {
                    hurt(c, it, me, c.R->slam_dmg);
                    int until = tick + c.R->slam_stun;
                    it.st_end = (short)(it.st == ST_IDLE ? until : imax_((int)it.st_end, until));
                    it.st = ST_STUNNED;
                    break;
                }
                int nx = it.px + dx, ny = it.py + dy;
                if (me.px == nx && me.py == ny) {
                    hurt(c, it, me, c.R->coll_dmg);
                    // (a weapon does not hurt its owner)
                    break;
                }
                it.px = (uchar)nx;
                it.py = (uchar)ny;
                if (it.hp > 0) {
                    uint got = pad_at(c, avail, nx, ny);
                    avail &= ~got;
                    later[1 - i] = imax_(later[1 - i], take(c, got, it, respawn, tick));
                }
            }
        }
        EACH for (int i = 0; i < 2; i++) grant(f[i], later[i]);
    }
    // what is thrown or shot
    EACH for (int i = 0; i < 2; i++) {
        int ai = t[i].atk;
        if (ai < 0) continue;
        if (ai == ice) {
            if (n_area >= GAREAS) {
                flags |= F_AREAS;
                continue;
            }
            uint a = (uint)i | (uint)ai << 8 | (uint)t[i].tx << 16 | (uint)t[i].ty << 24, b = (uint)tick | (uint)(tick + c.R->afuse[ai]) << 16;
            EACH for (int j = 0; j < GAREAS; j++) {
                if (j != n_area) continue;
                ba[j] = a;
                bb[j] = b;
            }
            n_area++;
        } else if (ai == gun) {
            if (n_shot >= GSHOTS) {
                flags |= F_SHOTS;
                continue;
            }
            if (iabs_(aimx[i]) > REACHN || iabs_(aimy[i]) > REACHN) {
                flags |= F_DIR;
                continue;
            }
            // knockback moves where the shot starts, not its direction
            uint at = (uint)f[i].px | (uint)f[i].py << 8;
            uint a = (uint)(i | (c.R->abounce[ai] << 1) | (ai << 3)) | at << 16, b = at | (uint)((aimy[i] + REACHN) * DIRW + aimx[i] + REACHN) << 16;
            EACH for (int j = 0; j < GSHOTS; j++) {
                if (j != n_shot) continue;
                sa[j] = a;
                sb[j] = b;
            }
            n_shot++;
        }
    }

    // shots, in the order they were fired
    uint fa[GSHOTS], fb[GSHOTS], past[GSHOTS];
    ulong walls[GSHOTS];
    EACH for (int j = 0; j < GSHOTS; j++) {
        bool there = j < n_shot;
        device const GSweep& w = c.sweeps[there ? (int)(sb[j] >> 16) * c.R->kmax + imin_((int)((sa[j] >> 8) & 255), c.R->kmax - 1) : 0];
        fa[j] = w.a;
        fb[j] = w.b;
        // (a shot that flies along the edge of the board may be on the tile past it: `past` is the way from the last tile there)
        int px = (int)((sa[j] >> 16) & 255), py = (int)(sa[j] >> 24), ix = imin_(px, c.R->w - 1), iy = imin_(py, c.R->h - 1);
        past[j] = (uint)(8 * (py - iy) + px - ix);
        walls[j] = c.near7[there ? iy * c.R->w + ix : 0];
    }
    bool blast[GAREAS];
    EACH for (int j = 0; j < GAREAS; j++) {
        uint a = j < n_area ? ba[j] : 0u;
        int o = 1 - (int)(a & 1);
        blast[j] = sees(c, (int)((a >> 16) & 255), (int)(a >> 24), o != 0 ? f[1].px : f[0].px, o != 0 ? f[1].py : f[0].py, ice_radius) && j < n_area && !(o != 0 ? invuln[1] : invuln[0]);
    }
    int kept = 0, hits[2] = {0, 0};
    EACH for (int j = 0; j < GSHOTS; j++) {
        if (j >= n_shot) continue;
        uint a = sa[j], b = sb[j];
        int px = (int)((a >> 16) & 255), py = (int)(a >> 24);
        bool mine = (a & 1) != 0;  // fighter 1's: it hits fighter 0
        if ((int)((a >> 8) & 255) >= c.R->kmax) {
            flags |= F_DIR;
            continue;
        }
        uint hx = (uint)((mine ? f[0].px : f[1].px) - px + 3), hy = (uint)((mine ? f[0].py : f[1].py) - py + 3);
        uint target = hx < 7 && hy < 7 && !(mine ? invuln[0] : invuln[1]) ? hy << 3 | hx : 64u;
        uint n = (fb[j] >> 6) & 7, stops = 0, met = 0;
        EACH for (int i = 0; i < SWT; i++) {
            uint tile = i < 5 ? (fa[j] >> (6 * i)) & 63 : fb[j] & 63, there = (uint)i < n ? 1u : 0u, at = tile + past[j];
            stops |= ((uint)(walls[j] >> (at - (at >> 3))) & there) << i;
            met |= (tile == target ? there : 0u) << i;
        }
        if ((stops | met) != 0) {
            int i = (int)ctz(stops | met);
            if (((stops >> i) & 1) == 0) {
                if (mine) hits[0]++;
                else hits[1]++;
                continue;
            }
            uint turn = (fb[j] >> (15 + 2 * i)) & 3;
            if ((a & 6) == 0 || turn == 0) continue;
            uint back = i == 0 ? 27u : (fa[j] >> (6 * (i - 1))) & 63;
            uint at = (uint)(px + way_x(back)) | (uint)(py + way_y(back)) << 8;
            a = ((a & 255) - 2) | at << 16;
            b = at | dir_flip(b >> 16, turn == 1, turn == 2) << 16;
        } else {
            uint end = (fb[j] >> 9) & 63;
            a = (a & 255) | ((a & 0xff00) + 0x100) | (uint)(px + way_x(end)) << 16 | (uint)(py + way_y(end)) << 24;
        }
        set_word(to, W_SHOTS + 2 * kept, a);
        set_word(to, W_SHOTS + 2 * kept + 1, b);
        kept++;
    }
    EACH for (int j = 0; j < GSHOTS; j++) {
        if (j < kept) continue;
        set_word(to, W_SHOTS + 2 * j, 0);
        set_word(to, W_SHOTS + 2 * j + 1, 0);
    }
    n_shot = kept;
    // (every hit does the same, and only up to what is left: they can be added up)
    if (gun >= 0) {
        int each = hit_damage(c.R->ad[gun], c.R->armor);
        EACH for (int i = 0; i < 2; i++) {
            int amount = f[1 - i].power != NO_POWER ? each * c.R->power_num / c.R->power_den : each, dealt = imin_((int)f[i].hp, hits[i] * amount);
            f[i].hp = (uchar)(f[i].hp - dealt);
            f[1 - i].dealt = (ushort)(f[1 - i].dealt + dealt);
        }
    }
    // blasts
    int left = 0;
    EACH for (int j = 0; j < GAREAS; j++) {
        if (j >= n_area) continue;
        int explodes = (short)(bb[j] >> 16);
        if (explodes == tick && blast[j]) {
            int amount = hit_damage(c.R->ad[ice], c.R->armor);
            if ((ba[j] & 1) != 0) hurt(c, f[0], f[1], amount);
            else hurt(c, f[1], f[0], amount);
        }
        if (explodes > tick) {
            set_word(to, W_AREAS + 2 * left, ba[j]);
            set_word(to, W_AREAS + 2 * left + 1, bb[j]);
            left++;
        }
    }
    EACH for (int j = 0; j < GAREAS; j++) {
        if (j < left) continue;
        set_word(to, W_AREAS + 2 * j, 0);
        set_word(to, W_AREAS + 2 * j + 1, 0);
    }
    n_area = left;

    // the zone, deaths and timers
    bool alive[2];
    EACH for (int i = 0; i < 2; i++) {
        if (cheb(f[i].px, f[i].py, c.R->cx, c.R->cy) > zone) {
            int amount = c.R->z_dbase + c.R->z_dstep * (f[i].outside / c.R->z_dticks);
            f[i].outside = (short)(f[i].outside + 1);
            f[i].hp = (uchar)(f[i].hp - imin_((int)f[i].hp, amount));
        } else {
            f[i].outside = 0;
        }
        alive[i] = f[i].hp > 0;
        if (!alive[i]) {
            f[i].st = ST_DEAD;
            continue;
        }
        f[i].cd_move = (uchar)imax_((int)f[i].cd_move - 1, 0);
        f[i].cd_dash = (uchar)imax_((int)f[i].cd_dash - 1, 0);
        EACH for (int k = 0; k < GATK; k++) f[i].cd_atk[k] = (uchar)imax_((int)f[i].cd_atk[k] - 1, 0);
        if ((f[i].st == ST_RECOVERING || f[i].st == ST_STUNNED) && f[i].st_end <= tick) f[i].st = ST_IDLE;
        if (f[i].st == ST_DASHING) {
            f[i].st = c.R->dash_rec > 0 ? ST_RECOVERING : ST_IDLE;
            if (c.R->dash_rec > 0) f[i].st_end = (short)(tick + c.R->dash_rec);
        }
        if (f[i].power != NO_POWER && f[i].power <= tick) f[i].power = NO_POWER;
    }
    zone = zone_at(c, tick);
    EACH for (int p = 0; p < GPADS; p++) {
        if (p < c.R->n_pads && ((avail >> p) & 1) == 0 && respawn[p] <= tick + 1) avail |= 1u << p;
    }
    if (alive[0] != alive[1]) {
        result = alive[0] ? 1 : 2;
    } else if (!alive[0]) {
        result = 3;
    } else if (tick + 1 >= c.R->max_ticks) {
        int a = f[0].hp, b = f[1].hp;
        if (a == b) {
            a = f[0].dealt;
            b = f[1].dealt;
        }
        result = a == b ? 3 : (a > b ? 1 : 2);
    }
    to.tick = (short)(tick + 1);
    to.zone = (uchar)zone;
    to.n_shot = (uchar)n_shot;
    to.n_area = (uchar)n_area;
    to.avail = (uchar)avail;
    to.result = (uchar)result;
    to.flags = (uchar)flags;
    EACH for (int p = 0; p < GPADS; p++) to.respawn[p] = respawn[p];
    to.f[0] = f[0];
    to.f[1] = f[1];
    return (uint)result | (flags != 0 ? 256u : 0u);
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

// The inputs that are not zero, as they are found. With `named` they get a name on the way.
struct Out {
    device ushort* idx;
    device float* val;
    int n;
    bool named;
    GName name;
};
inline void put(thread Out& o, int i, float v) {
    if (v == 0.0f || o.n >= CAPIN) return;
    o.idx[o.n] = (ushort)i;
    o.val[o.n] = v;
    o.n++;
    if (o.named) {
        uint x = as_type<uint>(v);
        o.name.a = (o.name.a ^ x ^ (uint)i * 0xc2b2ae35u) * 0x9e3779b1u;
        o.name.a ^= o.name.a >> 15;
        o.name.b = (o.name.b + x + (uint)i * 0x27d4eb2fu) * 0x85ebca77u;
        o.name.b = (o.name.b << 13 | o.name.b >> 19) ^ (o.name.b >> 7);
    }
}
inline void on(thread Out& o, int i) { put(o, i, 1.0f); }

inline void fighter_inputs(thread const World& c, thread const GF& f, int tick, int zone, int b, thread Out& o) {
    put(o, b, (float)f.hp / (float)c.R->max_hp);
    int buff = f.power == NO_POWER ? 0 : imax_((int)f.power - tick, 0);
    put(o, b + 1, (float)buff / 50.0f);
    if (buff > 0) on(o, b + 2);
    // (one of three states, or dead)
    if (f.st != ST_DEAD) on(o, b + (f.st == ST_IDLE ? 3 : (f.st == ST_STUNNED ? 4 : 5)));
    if (f.st != ST_IDLE) put(o, b + 6, (float)iclamp_((int)f.st_end - tick, 0, 12) / 12.0f);
    on(o, b + 7 + imin_((int)f.cd_move, 4));
    put(o, b + 12, (float)imin_((int)f.cd_dash, 12) / 12.0f);
    if (f.cd_dash <= 2) on(o, b + (f.cd_dash == 0 ? 13 : 14));
    uint all = cooldowns(f);
    EACH for (int want = 0; want < 3; want++) {
        int ai = c.R->kind_of[want];
        if (ai < 0) continue;
        int cd = cooldown(all, ai), m = imax_(c.R->acd[ai], 1);
        put(o, b + 15 + want, (float)imin_(cd, m) / (float)m);
        if (cd <= 2) on(o, b + (cd == 0 ? 18 : 21) + want);
    }
    int far = cheb(f.px, f.py, c.R->cx, c.R->cy);
    if (!c.sums) put(o, b + 24, (float)imin_(far, 15) / 15.0f);
    if (far > zone) on(o, b + 25);
    put(o, b + 26, (float)iclamp_(zone - far, -5, 10) / 10.0f);
}

// The board as fighter `x` stands in it; returns how many inputs are not zero.
// `c.sums`: the inputs that hang on one fighter's tile alone, or on the way from one to the other alone, are not listed one by
// one; three inputs past the network's own stand for them (`Tables::rows` has the weights of each such group added up).
// Memory is read in two rounds: the position; then the lines of sight, the shots' directions and how far they have flown.
inline int encode(thread const World& c, device const GPos& s, int x, thread Out& o) {
    int tick = s.tick, zone = s.zone, n_shot = s.n_shot, n_area = s.n_area;
    uint avail = s.avail;
    int respawn[GPADS];
    EACH for (int p = 0; p < GPADS; p++) respawn[p] = s.respawn[p];
    GF f = s.f[x], q = s.f[1 - x];
    uint sa[GSHOTS], sb[GSHOTS], ba[GAREAS], bb[GAREAS];
    EACH for (int j = 0; j < GSHOTS; j++) {
        sa[j] = word(s, W_SHOTS + 2 * j);
        sb[j] = word(s, W_SHOTS + 2 * j + 1);
    }
    EACH for (int j = 0; j < GAREAS; j++) {
        ba[j] = word(s, W_AREAS + 2 * j);
        bb[j] = word(s, W_AREAS + 2 * j + 1);
    }
    int dx = (int)q.px - f.px, dy = (int)q.py - f.py, w = c.R->w, h = c.R->h, gap = imax_(iabs_(dx), iabs_(dy));

    // the second round. Of every shot: which of the two it is meant for (0: `f`), where it stands from there and how it flies;
    // of every blast the same, and whether it reaches the one it is meant for
    bool in_sight = sees(c, f.px, f.py, q.px, q.py, c.R->sight);
    int side[GSHOTS], sx[GSHOTS], sy[GSHOTS], ticks[GSHOTS], octants[GSHOTS];
    EACH for (int j = 0; j < GSHOTS; j++) {
        bool there = j < n_shot;
        uint a = sa[j], b = sb[j];
        int dir = there ? (int)(b >> 16) : 0;
        device const GDir& d = c.dirs[dir];
        device const GSweep& g = c.sweeps[dir * c.R->kmax + (there ? imin_((int)((a >> 8) & 255), c.R->kmax - 1) : 0)];
        side[j] = there ? ((int)(a & 1) == x ? 1 : 0) : -1;
        int vx = side[j] != 0 ? q.px : f.px, vy = side[j] != 0 ? q.py : f.py, lx = d.dx, ly = d.dy;
        sx[j] = (int)((a >> 16) & 255) - vx;
        sy[j] = (int)(a >> 24) - vy;
        // on course: its line passes within half a tile of the fighter, ahead of it. `along` and `off` are both times the length of
        // (lx, ly), and so is what they are held against
        int rx = (vx - (int)(b & 255)) * 1000 - (lx < 0 ? -(int)g.fx : (int)g.fx), ry = (vy - (int)((b >> 8) & 255)) * 1000 - (ly < 0 ? -(int)g.fy : (int)g.fy);
        int along = rx * lx + ry * ly, off = iabs_(rx * ly - ry * lx);
        ticks[j] = along >= 0 && off <= d.near ? 1 + (along > d.far[0] ? 1 : 0) + (along > d.far[1] ? 1 : 0) + (along > d.far[2] ? 1 : 0) : 99;
        octants[j] = d.octant;
    }
    int area_side[GAREAS];
    bool reaches[GAREAS];
    EACH for (int j = 0; j < GAREAS; j++) {
        uint a = j < n_area ? ba[j] : 0u;
        area_side[j] = j < n_area ? ((int)(a & 1) == x ? 1 : 0) : -1;
        reaches[j] = sees(c, (int)((a >> 16) & 255), (int)(a >> 24), area_side[j] != 0 ? q.px : f.px, area_side[j] != 0 ? q.py : f.py, c.R->aradius[imax_(c.R->kind_of[1], 0)]);
    }

    fighter_inputs(c, f, tick, zone, 0, o);
    fighter_inputs(c, q, tick, zone, FS_, o);
    if (in_sight) on(o, B_SEE_);
    if (c.sums) {
        on(o, NET_IN + f.py * w + f.px);
        on(o, NET_IN + w * h + q.py * w + q.px);
        on(o, NET_IN + 2 * w * h + (dy + h - 1) * (2 * w - 1) + dx + w - 1);
    } else {
        if (gap <= 6) on(o, B_OPP_ + (dy + 6) * 13 + dx + 6);
        put(o, B_OFF_, (float)dx / 20.0f);
        put(o, B_OFF_ + 1, (float)dy / 20.0f);
        if (gap >= 1) on(o, B_DIST_ + imin_(gap, 13) - 1);
        on(o, B_SIDE_ + isign_(dx) + 1);
        on(o, B_SIDE_ + 3 + isign_(dy) + 1);
        on(o, B_SIDE_ + 6 + isign_(iabs_(dx) - iabs_(dy)) + 1);
        ulong mine = c.near7[f.py * w + f.px], around = c.near7[q.py * w + q.px];
        for (int k = 0; k < 49; k++) {
            if ((mine >> k) & 1) on(o, B_WALL_ + k);
        }
        // around the other: the 5 x 5 in the middle, and the ring around that, row by row
        int at = 0;
        for (int k = 0; k < 49; k++) {
            int r = k / 7, l = k % 7;
            bool inner = r > 0 && r < 6 && l > 0 && l < 6;
            if ((around >> k) & 1) on(o, inner ? B_WALL_T_ + (r - 1) * 5 + l - 1 : B_RING_ + at);
            if (!inner) at++;
        }
    }

    // what each has on its way to the other: first the tiles of the shots, a tile once
    EACH for (int j = 0; j < GSHOTS; j++) {
        if (side[j] < 0 || iabs_(sx[j]) > 4 || iabs_(sy[j]) > 4) continue;
        bool had = false;
        EACH for (int i = 0; i < GSHOTS; i++) had = had || (i < j && side[i] == side[j] && sx[i] == sx[j] && sy[i] == sy[j]);
        if (!had) on(o, B_THREAT_ + side[j] * THN + (sy[j] + 4) * 9 + sx[j] + 4);
    }
    EACH for (int a = 0; a < 2; a++) {
        int at = B_THREAT_ + a * THN + 81, soonest = 99, near_d = 999, near_dir = -1;
        EACH for (int j = 0; j < GSHOTS; j++) {
            if (side[j] != a) continue;
            int d = imax_(iabs_(sx[j]), iabs_(sy[j]));
            near_dir = d < near_d ? octants[j] : near_dir;
            near_d = imin_(d, near_d);
            soonest = imin_(soonest, ticks[j]);
        }
        if (soonest < 99) {
            on(o, at);
            on(o, at + soonest);
        }
        at += 5;
        if (near_dir >= 0) on(o, at + ((near_dir + 6) & 7));
        at += 8;
        int fuse = 99, bd = 999, bx = 0, by = 0;
        EACH for (int j = 0; j < GAREAS; j++) {
            if (area_side[j] != a) continue;
            if (reaches[j]) fuse = imin_(fuse, iclamp_((int)(short)(bb[j] >> 16) - tick, 0, 6));
            int rx = (int)((ba[j] >> 16) & 255) - (a != 0 ? q.px : f.px), ry = (int)(ba[j] >> 24) - (a != 0 ? q.py : f.py);
            int d = imax_(iabs_(rx), iabs_(ry));
            if (d < bd) {
                bd = d;
                bx = rx;
                by = ry;
            }
        }
        if (fuse < 99) {
            on(o, at);
            on(o, at + 1 + fuse);
        }
        at += 8;
        if (bd <= 2) on(o, at + (by + 2) * 5 + bx + 2);
    }
    EACH for (int i = 0; i < GPADS; i++) {
        if (i >= c.R->n_pads) continue;
        int b = B_PADS_ + 8 * i, px = c.R->pad_x[i], py = c.R->pad_y[i], left = respawn[i] - tick;
        int m = cheb(px, py, f.px, f.py), t = cheb(px, py, q.px, q.py);
        if (!c.sums) {
            put(o, b, (float)(px - f.px) / (float)w);
            put(o, b + 1, (float)(py - f.py) / (float)h);
            put(o, b + 3, c.R->pad_kind[i] == 1 ? 1.0f : -1.0f);
            put(o, b + 5, (float)imin_(m, 20) / 20.0f);
            put(o, b + 6, (float)imin_(t, 20) / 20.0f);
        }
        if (((avail >> i) & 1) != 0) {
            on(o, b + 4);
        } else {
            put(o, b + 2, (float)iclamp_(left, 0, 200) / 200.0f);
            put(o, B_SOON_ + 2 * i, (float)imax_(10 - imax_(left, 0), 0) / 10.0f);
            put(o, B_SOON_ + 2 * i + 1, (float)imax_(40 - imax_(left, 0), 0) / 40.0f);
        }
        if (m < t) on(o, b + 7);
    }
    put(o, B_CTX_, (float)tick / 600.0f);
    put(o, B_CTX_ + 1, (float)iclamp_(zone, 0, 15) / 15.0f);
    if (!c.sums) on(o, B_CTX_ + 2);
    return o.n;
}
inline Out inputs_at(device ushort* idx, device float* val, bool named) {
    Out o;
    o.idx = idx;
    o.val = val;
    o.n = 0;
    o.named = named;
    o.name = GName{0x243f6a88u, 0x13198a2eu};
    return o;
}

// ---------------------------------------------------------------- turn lists (pvnet.rs `turns_full`, pvsearch.rs `lists_at`)

inline int kind_of_turn(uint code) {
    int mv = (int)(code & 15) - 2, dash = (int)((code >> 4) & 15) - 2;
    int m = dash >= 0 ? 9 + dash : (mv >= 0 ? 1 + mv : 0);
    uint a = code >> 8;
    return m * 4 + ((a & 7) >= 2 ? 1 + imin_((int)((a >> 3) & 7), 2) : 0);
}

// The turns fighter `f` may take, one way of moving at a time (`m`: 0 stays, 1 to 8 a step, 9 to 16 a dash), so that every way
// can have a thread of its own; `o` is the other fighter. Each turn has a place of its own in `out`, in the engine's order: 0 only
// moves, 1 to 3 shoot at a tile, 4 is the shot past a corner or off a wall that reaches the other, 5 the burst, 6 to 8 throw at a
// tile, 9 throws where the blast takes in the other out of sight. Returns which places hold a turn, a bit each. Memory is read once, all of it together.
#define MOVES 17
#define MOVE_TURNS 10
#define BY_GUN 0x1eu
#define BY_RING 0x20u
#define BY_ICE 0x3c0u
inline uint turns_of(thread const World& c, thread const GF& f, thread const GF& o, int x, constant GAims& aim, int m, thread uint* out) {
    int w = c.R->w, h = c.R->h, gun = c.R->kind_of[0], ice = c.R->kind_of[1], ring = c.R->kind_of[2];
    bool dash = m > 8, steps = m > 0 && !dash;
    int dir = steps ? m - 1 : 0;
    // where it would shoot from (a step off the board is blocked: then this is not used)
    int fx = iclamp_(f.px + (steps ? dxs(dir) : 0), 0, w - 1), fy = iclamp_(f.py + (steps ? dys(dir) : 0), 0, h - 1);
    int gap = cheb(f.px, f.py, o.px, o.py);
    bool sight = sees(c, f.px, f.py, o.px, o.py, c.R->sight);
    bool blocked = step_blocked(c, f.px, f.py, dir);
    int way = 2 * ((fy * w + fx) * w * h + o.py * w + o.px);
    int ax = c.reach[way], ay = c.reach[way + 1], bx = c.bounce[way], by = c.bounce[way + 1];

    bool idle = f.st == ST_IDLE;
    uint mv = !idle || m == 0 ? 0u : (dash ? (uint)(m - 7) << 4 : (uint)(m + 1));
    out[0] = mv;
    if (!idle) return m == 0 ? 1 : 0;
    if (dash && f.cd_dash != 0) return 0;
    if (steps && (f.cd_move != 0 || blocked || (fx == o.px && fy == o.py))) return 0;
    uint cds = cooldowns(f), have = 1;
    bool shoots = gun >= 0 && cooldown(cds, gun) == 0, throws = ice >= 0 && cooldown(cds, ice) == 0;
    // what it aims at: the other, or where that one may be
    int tx[3], ty[3];
    uint aims = 0;
    EACH for (int k = 0; k < 3; k++) {
        tx[k] = sight ? o.px : aim.x[x][k];
        ty[k] = sight ? o.py : aim.y[x][k];
        bool had = tx[k] == f.px && ty[k] == f.py;
        EACH for (int j = 0; j < 3; j++) had = had || (j < k && tx[j] == tx[k] && ty[j] == ty[k]);
        aims |= (sight ? k == 0 : k < aim.n[x] && !had) ? 1u << k : 0u;
    }
    EACH for (int k = 0; k < 3; k++) {
        if (((aims >> k) & 1) == 0) continue;
        out[1 + k] = mv | code_attack(gun, tx[k], ty[k]);
        out[6 + k] = mv | code_attack(ice, tx[k], ty[k]);
        if (shoots) have |= 2u << k;
        if (throws && cheb(f.px, f.py, tx[k], ty[k]) <= c.R->arange[ice]) have |= 64u << k;
    }
    int corner = aim.corner[x];
    if (shoots && corner > 0 && !dash && !sight && cheb(fx, fy, o.px, o.py) <= c.R->sight && !(fx == o.px && fy == o.py)) {
        // the shot that reaches the other past a corner (at its own tile when it points there), or off a wall
        uint a = 0;
        if (ax != 0 || ay != 0) a = ax * (o.py - fy) == ay * (o.px - fx) ? code_attack(gun, o.px, o.py) : code_attack(gun, fx + ax, fy + ay);
        else if (corner > 1 && c.R->abounce[gun] > 0 && c.R->aspeed[gun] == 2 && (bx != 0 || by != 0)) a = code_attack(gun, fx + bx, fy + by);
        out[4] = mv | a;
        bool had = a == 0;
        EACH for (int k = 0; k < 3; k++) had = had || (((aims >> k) & 1) != 0 && out[1 + k] == out[4]);
        if (!had) have |= 16;
    }
    if (throws && corner > 2 && !dash && !sight) {
        // at the other's tile when that is in view from here, else beside it (`MapData::throw_aim`)
        int far = imin_(c.R->arange[ice], c.R->sight), ix = o.px, iy = o.py;
        uint round = c.free[w * h + o.py * w + o.px], most = 0;
        bool own = !(fx == o.px && fy == o.py) && sees(c, fx, fy, o.px, o.py, far);
        EACH for (int k = 0; k < 8; k++) {
            int qx = o.px + ((0x9224 >> (2 * k)) & 3) - 1, qy = o.py + ((0xa940 >> (2 * k)) & 3) - 1;  // (row by row)
            uint n = (round >> (4 * k)) & 15;
            bool open = !(qx == fx && qy == fy) && sees(c, fx, fy, qx, qy, far);
            if (!own && open && n > most) {
                most = n;
                ix = qx;
                iy = qy;
            }
        }
        out[9] = mv | code_attack(ice, ix, iy);
        bool had = !own && most == 0;
        EACH for (int k = 0; k < 3; k++) had = had || (!own && ((aims >> k) & 1) != 0 && out[6 + k] == out[9]);
        if (!had) have |= 512;
    }
    out[5] = mv | code_burst(ring);
    if (ring >= 0 && cooldown(cds, ring) == 0 && (gap <= 3 || (dash && gap <= 3 + c.R->dash_dist))) have |= BY_RING;
    return have;
}
// all of them, one way of moving after another
inline int turns(thread const World& c, device const GPos& s, int x, constant GAims& aim, thread uint* out) {
    GF f = s.f[x], o = s.f[1 - x];
    int n = 0;
    for (int m = 0; m < MOVES; m++) {
        uint code[MOVE_TURNS], have = turns_of(c, f, o, x, aim, m, code);
        for (int i = 0; i < MOVE_TURNS; i++) {
            if ((have >> i) & 1) out[n++] = code[i];
        }
    }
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
// The network (as gpunet's kernels): 643 inputs, H1 and H2 hidden, OUT numbers. Weights in half floats, all
// three layers in one buffer, the biases in another. NV: the most views of a batch, a multiple of 32. ROWS: the first
// layer's inputs, with the groups of `Tables::rows` after the network's own.
#define ACT(z) ((z) / (1.0f + abs(z)))
#define W2 (ROWS * H1)
#define W3 (W2 + H1 * H2)
#define TABLES constant GRules& rules [[buffer(0)]], device const uchar* walls [[buffer(1)]], device const uint* free [[buffer(2)]], device const uchar* los [[buffer(3)]], device const ulong* near7 [[buffer(4)]], device const GSweep* sweeps [[buffer(5)]], device const GDir* dirs [[buffer(6)]], device const schar* reach [[buffer(7)]], device const schar* bounce [[buffer(8)]]
#define WORLD World c; c.R = &rules; c.walls = walls; c.free = free; c.los = los; c.near7 = near7; c.sweeps = sweeps; c.dirs = dirs; c.reach = reach; c.bounce = bounce; c.sums = true

// What the network said before. A search asks it about a third to half of its boards more than once: positions that differ in what
// the network is not told. So `KNOWN` boards keep a place by the name of their inputs, with the network's numbers; a board that
// has one skips the network, and one that has none takes the place of whichever was there. Only the ones that are new have a row
// in the layers between; the numbers of all of them end up in `out`, the known ones' in its last rows.
struct GFresh {     // of a batch
    uint now;       // its number, 0: nothing is looked up or kept, every view has the row of its own number
    uint n, had;    // views that are new, views that are known
    uint lists;     // views whose list of turns is written: a batch counts when that is all of them
};
struct GSeen {      // of a view
    uint a, b;      // the name of its inputs
    uint row;       // where in `out` its numbers are
    uint view;      // (of a row) the view that has it
};
struct GKnown {     // a board: its name, the batch that wrote it last, the network's score; its other numbers are in `kept`
    uint a, b, now;
    float v;
};
#define FRESH device GFresh* fresh [[buffer(12)]], device GSeen* seen [[buffer(13)]]
#define NEW_ROWS(f) ((f).now != 0 ? (f).n : 2 * (value >> 16))
#define PLACE ((value & 0xffff) / (NV / 2))

// first layer: only the inputs that are not zero; its result for all views in half floats. A thread does as many units as 32
// threads leave it (16 of 512) and reads each input's number and value once for all of them.
#define FOURS (H1 / 128)
kernel void first(device const ushort* idx [[buffer(22)]], device const float* val [[buffer(23)]], device const ushort* cnt [[buffer(24)]],
                  device const half* w [[buffer(25)]], device const float* b [[buffer(26)]], device half* a1 [[buffer(27)]], FRESH, constant uint& value [[buffer(30)]], uint2 p [[thread_position_in_grid]]) {
    if (p.y >= NEW_ROWS(fresh[PLACE])) return;
    int v = seen[p.y].view, at = p.x * 4 * FOURS;
    float4 z[FOURS];
    for (int i = 0; i < FOURS; i++) z[i] = float4(((device const packed_float4*)(b + at))[i]);
    int n = cnt[v];
    idx += v * CAPIN;
    val += v * CAPIN;
    for (int k = 0; k < n; k++) {
        device const packed_half4* row = (device const packed_half4*)(w + idx[k] * H1 + at);
        float x = val[k];
        for (int i = 0; i < FOURS; i++) z[i] += x * float4(row[i]);
    }
    for (int i = 0; i < FOURS; i++) ((device packed_half4*)(a1 + p.y * H1 + at))[i] = packed_half4(half4(ACT(z[i])));
}
// a tile of `TILE` views by 32 units: a1 x w2, bias and curve in place. (Tiles of 32 views take twice as long, and a small
// batch does not fill the GPU's cores with them; a side must be a multiple of 16)
#define TILE 16
kernel void second(device half* w [[buffer(25)]], device const float* b [[buffer(26)]], device half* a1 [[buffer(27)]], device half* a2 [[buffer(28)]], FRESH, constant uint& value [[buffer(30)]], uint2 g [[threadgroup_position_in_grid]]) {
    if (g.y * TILE >= NEW_ROWS(fresh[PLACE])) return;
    using namespace mpp; using namespace mpp::tensor_ops;
    constexpr auto d = matmul2d_descriptor(TILE, 32, static_cast<int>(dynamic_extent), false, false, false);
    matmul2d<d, execution_simdgroup> op;
    tensor<device half, dextents<int32_t, 2>, tensor_inline> A(a1, dextents<int32_t, 2>(H1, NV)), W(w + W2, dextents<int32_t, 2>(H2, H1)), O(a2, dextents<int32_t, 2>(H2, NV));
    auto mA = A.slice(0, g.y * TILE); auto mW = W.slice(g.x * 32, 0); auto mO = O.slice(g.x * 32, g.y * TILE);
    auto c = op.template get_destination_cooperative_tensor<decltype(mA), decltype(mW), half>();
    op.run(mA, mW, c);
    for (uint16_t i = 0; i < c.get_capacity(); i++) if (c.is_valid_element(i)) { auto at = c.get_multidimensional_index(i); float z = float(c[i]) + b[H1 + g.x * 32 + at[0]]; c[i] = half(ACT(z)); }
    c.store(mO);
}
// a tile of the last layer, 24 numbers wide: a2 x w3 and the bias
kernel void third(device half* w [[buffer(25)]], device const float* b [[buffer(26)]], device half* a2 [[buffer(28)]], device float* out [[buffer(29)]], FRESH, constant uint& value [[buffer(30)]], uint2 g [[threadgroup_position_in_grid]]) {
    if (g.y * TILE >= NEW_ROWS(fresh[PLACE])) return;
    using namespace mpp; using namespace mpp::tensor_ops;
    constexpr auto d = matmul2d_descriptor(TILE, 24, static_cast<int>(dynamic_extent), false, false, false);
    matmul2d<d, execution_simdgroup> op;
    tensor<device half, dextents<int32_t, 2>, tensor_inline> A(a2, dextents<int32_t, 2>(H2, NV)), W(w + W3, dextents<int32_t, 2>(OUT, H2));
    tensor<device float, dextents<int32_t, 2>, tensor_inline> O(out, dextents<int32_t, 2>(OUT, NV));
    auto mA = A.slice(0, g.y * TILE); auto mW = W.slice(g.x * 24, 0); auto mO = O.slice(g.x * 24, g.y * TILE);
    auto c = op.template get_destination_cooperative_tensor<decltype(mA), decltype(mW), float>();
    op.run(mA, mW, c);
    for (uint16_t i = 0; i < c.get_capacity(); i++) if (c.is_valid_element(i)) { auto at = c.get_multidimensional_index(i); c[i] += b[H1 + H2 + g.x * 24 + at[0]]; }
    c.store(mO);
}
// The search tree as it lies in memory, for the processor and the graphics chip.

#ifdef __METAL_VERSION__
inline uint aadd(device uint* p, uint v) { return atomic_fetch_add_explicit((device atomic_uint*)p, v, memory_order_relaxed); }
inline uint aswap(device uint* p, uint v) { return atomic_exchange_explicit((device atomic_uint*)p, v, memory_order_relaxed); }
#else
inline uint aadd(uint* p, uint v) { uint o = *p; *p += v; return o; }
#endif

#define NONE 0xffffffffu

struct GAct {
    uint code;
    float prior;
    uint n;
    float w;  // from this fighter's side
};
struct GNode {
    uint parent, pair;  // pair: fighter 0's turn << 16 | fighter 1's
    uint n;             // lines that went on from here
    float w;            // their results for fighter 0, added up
    float v;            // the network's value for fighter 0
    uint acts[2];       // where each list of turns starts
    uint len;           // fighter 0's length | fighter 1's << 16
    uint hi[2];         // no turn at or past this place has been tried
    uint q;             // N_AWAY, N_READY, N_SEEN or N_SAME (`flow.h`)
    uint place;         // the line that waits for it + 1
    uint weave;         // lines that wait below it
    uint result;        // as `GPos::result`
    uint same;          // with N_SAME: the place of the same position, that this way leads to; else 1 when several ways lead here
    uint spare;         // its place in the table of children
};
// what the lists of turns are made with
struct GCfg {
    float even;     // the part of the shares that all turns get alike
    uint max_acts;  // turns there is room for
};

inline uint mix(uint h) {
    h ^= h >> 16;
    h *= 0x7feb352du;
    h ^= h >> 15;
    h *= 0x846ca68bu;
    return h ^ (h >> 16);
}
inline uint key_of(uint node, uint pair) { return mix(node * 0x9e3779b9u ^ mix(pair)); }
inline float outcome_of(uint result) { return result == 1 ? 1.0f : (result == 2 ? -1.0f : 0.0f); }
inline void new_act(device GAct& a, uint code, float prior) {
    a.code = code;
    a.prior = prior;
    a.n = 0;
    a.w = 0.0f;
}
#define NETIN device ushort* idx [[buffer(22)]], device float* val [[buffer(23)]], device ushort* cnt [[buffer(24)]]
// a way of moving's number for one of the attacks
inline float attack_of(float4 z, int attack) { return attack <= 0 ? z.y : (attack == 1 ? z.z : z.w); }
// A list of turns with its shares, by one SIMD group: a thread for every way of moving (`turns_of`).
// `logits`: the network's numbers for the kinds of turn, four for each way of moving: the move alone and with each attack. All
// turns of a kind have the same share, so a thread has four shares to work out, whatever it aims at.
// `codes` and `pool`: room for the turns of the whole list and their shares, which are there for all threads when this returns, in
// the engine's order. Returns how many. As `turns` and `shares`.
inline uint listed(thread const World& c, thread const GF& f, thread const GF& o, int x, constant GAims& aim, device const float* logits, float even, uint m, threadgroup uint* codes, threadgroup float* pool) {
    float4 z = float4(((device const packed_float4*)(logits + 4 * min(m, MOVES - 1u)))[0]);
    uint code[MOVE_TURNS];
    uint have = turns_of(c, f, o, x, aim, (int)min(m, MOVES - 1u), code);
    if (m >= MOVES) have = 0;
    uint n = popcount(have), at = simd_prefix_exclusive_sum(n), total = simd_sum(n);
    // (the burst is one turn at most)
    int gun = min(c.R->kind_of[0], 2), ice = min(c.R->kind_of[1], 2), ring = min(c.R->kind_of[2], 2);
    uint guns = popcount(have & BY_GUN), ices = popcount(have & BY_ICE);
    float alone = z.x, shot = attack_of(z, gun) - log((float)max(guns, 1u)), burst = attack_of(z, ring), thrown = attack_of(z, ice) - log((float)max(ices, 1u));
    float top = (have & 1) != 0 ? alone : -1e30f;
    if (guns != 0) top = max(top, shot);
    if ((have & BY_RING) != 0) top = max(top, burst);
    if (ices != 0) top = max(top, thrown);
    top = simd_max(top);
    alone = (have & 1) != 0 ? exp(alone - top) : 0.0f;
    shot = guns != 0 ? exp(shot - top) : 0.0f;
    burst = (have & BY_RING) != 0 ? exp(burst - top) : 0.0f;
    thrown = ices != 0 ? exp(thrown - top) : 0.0f;
    float scale = (1.0f - even) / max(simd_sum(alone + (float)guns * shot + burst + (float)ices * thrown), 1e-9f), flat = even / (float)total;
    EACH for (uint i = 0; i < MOVE_TURNS; i++) {
        if (((have >> i) & 1) == 0) continue;
        uint to = at + popcount(have & ((1u << i) - 1));
        codes[to] = code[i];
        pool[to] = (i == 0 ? alone : (i < 5 ? shot : (i == 5 ? burst : thrown))) * scale + flat;
    }
    threadgroup_barrier(mem_flags::mem_threadgroup);
    return total;
}
// Where turn `i` of a list of `total` stands in it: the largest share first, turns with the same share in the engine's order.
inline uint place_of(threadgroup const float4* pool, uint total, uint i) {
    float p = ((threadgroup const float*)pool)[i];
    uint place = 0;
    uint4 at = {0, 1, 2, 3};
    for (uint k = 0; 4 * k < total; k++, at += 4) {
        float4 q = pool[k];
        uint4 before = select(uint4(0), uint4(1), (q > p || (q == p && at < i)) && at < total);
        place += before.x + before.y + before.z + before.w;
    }
    return place;
}
// One SIMD group's work written once: as Metal every value `vf`, `vu`, `vb` is a thread's own number, as C++ it is all 32 of
// them. What all threads do together (`simd_sum` and the like) has Metal's names. Ways that part are not written with `if` but
// with `select`, or with `LANES(who) { .. }`, which runs for the threads of `who`, with `AT(v)` for a thread's own number.
#ifdef __METAL_VERSION__
typedef float vf;
typedef uint vu;
typedef bool vb;
#define LANES(who) if (who)
#define AT(v) (v)
inline vu lane_numbers(uint m) { return m; }
inline float to_f(uint v) { return (float)v; }
inline bool lanes_any(bool v) { return simd_any(v); }
inline float min_of(float a, float most) { return clamp(a, 0.0f, most); }
inline float share_out(vf v, uint lane) { return simd_shuffle(v, (ushort)lane); }
inline uint share_out(vu v, uint lane) { return simd_shuffle(v, (ushort)lane); }
inline uint lanes_of(vb v, uint m) { return simd_or(v ? 1u << m : 0u); }
#define LANE_BITS(v) lanes_of(v, m)
#else
#define GROUP 32
struct vb { bool x[GROUP]; };
struct vf {
    float x[GROUP];
    vf() {}
    vf(float v) { for (uint i = 0; i < GROUP; i++) x[i] = v; }
};
struct vu {
    uint x[GROUP];
    vu() {}
    vu(uint v) { for (uint i = 0; i < GROUP; i++) x[i] = v; }
    explicit vu(const vf& v) { for (uint i = 0; i < GROUP; i++) x[i] = (uint)v.x[i]; }
};
static inline vf to_f(const vu& v) { vf r; for (uint i = 0; i < GROUP; i++) r.x[i] = (float)v.x[i]; return r; }
#define LANE_OP(T, R, op) \
    static inline R operator op(const T& a, const T& b) { R r; for (uint i = 0; i < GROUP; i++) r.x[i] = a.x[i] op b.x[i]; return r; }
LANE_OP(vf, vf, +) LANE_OP(vf, vf, -) LANE_OP(vf, vf, *) LANE_OP(vf, vf, /) LANE_OP(vf, vb, <) LANE_OP(vf, vb, >) LANE_OP(vf, vb, <=) LANE_OP(vf, vb, >=) LANE_OP(vf, vb, ==)
LANE_OP(vu, vu, +) LANE_OP(vu, vu, -) LANE_OP(vu, vb, <) LANE_OP(vu, vb, >) LANE_OP(vu, vb, >=) LANE_OP(vu, vb, ==) LANE_OP(vu, vb, !=)
LANE_OP(vb, vb, &&) LANE_OP(vb, vb, ||)
static inline vb operator!(const vb& a) { vb r; for (uint i = 0; i < GROUP; i++) r.x[i] = !a.x[i]; return r; }
static inline vf select(const vf& a, const vf& b, const vb& c) { vf r; for (uint i = 0; i < GROUP; i++) r.x[i] = c.x[i] ? b.x[i] : a.x[i]; return r; }
static inline vu select(const vu& a, const vu& b, const vb& c) { vu r; for (uint i = 0; i < GROUP; i++) r.x[i] = c.x[i] ? b.x[i] : a.x[i]; return r; }
static inline vf floor(const vf& a) { vf r; for (uint i = 0; i < GROUP; i++) r.x[i] = floorf(a.x[i]); return r; }
static inline vf clamp(const vf& a, float lo, float hi) { vf r; for (uint i = 0; i < GROUP; i++) r.x[i] = a.x[i] < lo ? lo : (a.x[i] > hi ? hi : a.x[i]); return r; }
// from none to `most`
static inline vf min_of(const vf& a, const vf& most) { vf r; for (uint i = 0; i < GROUP; i++) r.x[i] = a.x[i] > 0.0f ? (a.x[i] > most.x[i] ? most.x[i] : a.x[i]) : 0.0f; return r; }
static inline float simd_max(const vf& a) { float r = a.x[0]; for (uint i = 1; i < GROUP; i++) r = a.x[i] > r ? a.x[i] : r; return r; }
static inline uint simd_min(const vu& a) { uint r = a.x[0]; for (uint i = 1; i < GROUP; i++) r = a.x[i] < r ? a.x[i] : r; return r; }
static inline uint simd_sum(const vu& a) { uint r = 0; for (uint i = 0; i < GROUP; i++) r += a.x[i]; return r; }
static inline vu simd_prefix_exclusive_sum(const vu& a) { vu r; uint s = 0; for (uint i = 0; i < GROUP; i++) { r.x[i] = s; s += a.x[i]; } return r; }
static inline uint LANE_BITS(const vb& a) { uint r = 0; for (uint i = 0; i < GROUP; i++) r |= a.x[i] ? 1u << i : 0u; return r; }
static inline bool lanes_any(const vb& a) { return LANE_BITS(a) != 0; }
#define LANES(who) for (uint L_ = 0; L_ < GROUP; L_++) if ((who).x[L_])
#define AT(v) (v).x[L_]
static inline vu lane_numbers(uint) { vu r; for (uint i = 0; i < GROUP; i++) r.x[i] = i; return r; }
static inline float share_out(const vf& v, uint lane) { return v.x[lane]; }
static inline uint share_out(const vu& v, uint lane) { return v.x[lane]; }
#endif
// what wave.h needs from Metal, as wave.cpp has it for the processor
inline float4 as_floats(uint4 v) { return as_type<float4>(v); }
inline uint amax(device uint* p, uint v) { return atomic_fetch_max_explicit((device atomic_uint*)p, v, memory_order_relaxed); }
inline bool acas(device uint* p, uint was, uint v) { return atomic_compare_exchange_weak_explicit((device atomic_uint*)p, &was, v, memory_order_relaxed, memory_order_relaxed); }
inline void faddd(device float* p, float v) { atomic_fetch_add_explicit((device atomic_float*)p, v, memory_order_relaxed); }
#define ONE_LANE if (simd_is_first())
inline uint from_one(uint v) { return simd_broadcast_first(v); }
typedef half GRow;
inline void row_put(device GRow* to, device const float* from) { EACH for (uint i = 0; i < OUT / 4; i++) ((device packed_half4*)to)[i] = packed_half4(half4(float4(((device const packed_float4*)from)[i]))); }
inline float row_score(device const GRow* r) { return r[0]; }
#define ITEM_BITS 12
// The search in waves, all of it on the graphics chip: the tree lies in memory both chips see, and the chip makes its own lines.
//
// A wave sends up to `WAsk::width` lines down from the root at once, works out the new positions they end at, and counts what
// came of them; then the next one begins. Nobody but the chip has to do anything for that. The steps, each over many at once:
//   wave_open            one thread      how many lines, and everything of the last wave back to none
//   wave_split (level)   a SIMD group    a position that several lines came to: how many of them go on to each of the positions
//                                        after it. Down to `LEVELS` positions; by then nearly all go by themselves
//   wave_walk            a line          on by itself to the end of its way
//   wave_grow, _lists    a position      where a second line comes to: its place in the store, its lists of turns
//   wave_leaf, _read     a new position  the turns played; the board as each fighter sees it, and whether the network knows it
//   (the network, for the boards that are new)
//   wave_learn           a board         the network's numbers are kept
//   wave_back            a line          its result, counted at the positions it went by alone
//   wave_up (level)      a position      and at those where lines went together, added up on the way
// The tree has no crossings, so in a wave a position is met by one item of `wave_split` or by one line of `wave_walk` and by
// nothing else: what is read there needs no lock, and only the sums on the way back do.
//
// Most new positions are never seen again. So a position gets its lists of turns, by far the largest part of it, only when a
// second line comes there; until then it says where the network's numbers for its two boards are (`rows`).
//
// A line whose board is still with the Neural Engine does not wait, nor does anybody for it: it counts at once with the average
// of the position before it, and what the board is worth more or less than that is added all the way up when it is known
// (`wave_late`). Its position is `W_AWAY` until then, and lines that come there meanwhile are dropped.

#define LEVELS 12
#define TAIL 48          /* positions a line goes by itself, at most */
#define ITEMS (1u << ITEM_BITS) /* places for the items of a level: half of WMAX, the most lines of a wave */
#define WMAX (2 * ITEMS)
#define SEQ_MOST 16      /* lines of a position picked one after another, at most */
#define NODE_BITS_ 23
#define KIDS 4           /* places in a bucket of the table of children: 64 bytes */
#define ACT_STEP 8       /* turns a list's room is a multiple of; its place is counted in these */

struct WNode {
    uint n;             // lines that went on from here
    float w;            // their results for fighter 0, added up
    float v;            // the network's value for fighter 0
    uint len;           // fighter 0's length | fighter 1's << 16; 0 until there are lists
    uint parent, pair;  // pair: fighter 0's turn << 16 | fighter 1's
    uint at[2];         // where its lists are, in `ACT_STEP`s; before that the numbers of its two boards (`WCount::rows`)
    uint place;         // where it stands in the table of children
    uint grown;         // its place among the positions + 1, 0: it has none
    uint state;         // W_READY, 1 to 3 how the game ended, W_AWAY
    uint spare;
};
#define W_READY 0
#define W_AWAY 4

struct WKid {
    uint from, id;      // the position | the round << NODE_BITS_; the child + 1
    uint at[2];         // where the child's lists are, 0: it has none, ENDED: the game is over there | the pair's turn << 24
};
#define ENDED 0xffffffu
struct WBoard {         // a board the network was asked about: its name, the wave that wrote it, where its numbers are
    uint a, b, now, row;
};

struct WItem {          // several lines at one position
    uint node, q, at[2];
    uint up, x, y;      // the item before it, and the two turns taken there
    uint way;           // a number made of the turns that lead here: the same whatever order the threads came in
};
struct WLine {
    uint item, x, y;    // the item it comes from, and the two turns taken there
    uint node;          // where it is; with L_NEW: the position before the new one
    uint pair;          // with L_NEW: the turns
    uint at[2];
    uint state, len;    // `len`: steps in its tail
    uint leaf;          // its new position's place in this wave + 1, 0 none
    float v;
    uint id;            // the new position
    uint many;          // how many lines it stands for: more than one only where the game ends
};
enum { L_ON = 0, L_NEW = 1, L_GROW = 2, L_AGAIN = 3, L_VALUE = 4, L_STOP = 5 };
struct WStep { uint node, x, y; };
struct WSum { uint n; float w; };

struct WCfg {
    float c, fpu, even, cap;      // `cap`: at most 1 + cap * lines-so-far of a wave go on from a position
    float share;                  // a wave has at most this part of the lines so far
    uint first;                   // and at least so many
    uint pair_n, seq;             // positions with fewer lines, and any with no more than `seq` of this wave, pick one after another
    uint max_nodes, max_grown, max_acts, ring;  // ring: boards whose numbers are kept, a power of two
    uint known_mask, kid_mask, round, spare;
    float odds[TURNS_MAX + 1];    // with `WAsk::first_x`: the other fighter's turns' shares, added up
};
// what a hand-over says (slot 30)
struct WAsk {
    uint value;                   // 0 (the network's kernels look here)
    uint width, stop, root;       // lines at most; none once so many went through the root
    int first_x;                  // the fighter whose first turn is given, -1 none
    uint first_turn;
    uint level;                   // (of `wave_split` and `wave_up`)
    uint spare;
};
#define A_SPLIT 0                 /* and one for every level more */
#define A_WALK 12
#define A_GROW 13
#define A_LISTS 14
#define A_LEAF 15
#define A_READ 16
#define A_FIRST 17
#define A_SECOND 18
#define A_THIRD 19
#define A_LEARN 20
#define A_BACK 21
#define A_UP 22                   /* and one for every level more */
#define A_ALL (A_UP + LEVELS)
struct WCount {
    // the store
    uint nodes, grown, acts, rows;       // `rows`: boards the network has read since the start; the last `ring` of them are there
    // what the search did since the tree was planted
    uint lines, waves, full, bad;        // full: 1, the store had no room for the next wave
    uint stopped, met, capped, deep;     // lines dropped at a position that is away; those that ended where another did; over the limit
    uint steps, alone, grows, again;     // steps by lines alone; lines that went alone; positions that got their lists; boards read twice
    // the wave
    uint now, wide, lines_now, leaves, growing;
    uint spare[3];
    uint items[LEVELS];
    uint args[A_ALL][3];
};

struct Wave {
    constant WCfg* C;
    constant WAsk* A;
    device WCount* N;
    device WNode* nodes;
    device GPos* pos;
    device GAct* acts;
    device WKid* kids;
    device WBoard* boards;
    device GRow* rows;
    device GFresh* fresh;
    device GSeen* seen;
    // of the wave
    device WItem* items;       // ITEMS a level
    device WSum* sums;
    device WLine* lines;
    device WStep* tails;       // TAIL a line
    device uint* leaf;         // the line of each new position
    device uint* grow;         // the line of each position that gets its lists
    device GPos* leaf_pos;
    device uint* leaf_row;     // two a new position: the board's number
};
// bytes of the wave's own memory, and where each part of it begins
#define SC_ITEMS 0
#define SC_SUMS (SC_ITEMS + LEVELS * ITEMS * sizeof(WItem))
#define SC_LINES (SC_SUMS + LEVELS * ITEMS * sizeof(WSum))
#define SC_TAILS (SC_LINES + WMAX * sizeof(WLine))
#define SC_LEAF (SC_TAILS + WMAX * TAIL * sizeof(WStep))
#define SC_GROW (SC_LEAF + WMAX * sizeof(uint))
#define SC_POS (SC_GROW + WMAX * sizeof(uint))
#define SC_ROW (SC_POS + WMAX * sizeof(GPos))
#define SC_ALL (SC_ROW + 2 * WMAX * sizeof(uint))

inline device WItem& item_at(thread const Wave& t, uint l, uint i) { return t.items[(l << ITEM_BITS) + i]; }
inline device WSum& sum_at(thread const Wave& t, uint item) { return t.sums[item]; }

// `total` more in a list whose kernel takes 1 << `by` of them a thread group: where they go
inline uint more(device uint* count, device uint* groups, uint total, uint by) {
    uint base = aadd(count, total), all = (1u << by) - 1;
    uint g = ((base + total + all) >> by) - ((base + all) >> by);
    if (g != 0) aadd(groups, g);
    return base;
}
// SIMD groups that work on one item of a level: at the root and next to it there are many pairs of turns to go through
inline uint parts_of(uint l) { return l == 0 ? 8 : (l == 1 ? 4 : (l == 2 ? 2 : 1)); }

inline bool kid_free(thread const Wave& t, uint from) { return from >> NODE_BITS_ != t.C->round; }
inline WKid kid_of(uint4 e) { WKid k; k.from = e.x; k.id = e.y; k.at[0] = e.z; k.at[1] = e.w; return k; }
// the child that the pair of turns leads to; `id` 0: none
inline WKid find_kid(thread const Wave& t, uint node, uint i, uint j) {
    uint own = node | t.C->round << NODE_BITS_;
    for (uint h = key_of(node, i << 16 | j) & t.C->kid_mask;; h = (h + 1) & t.C->kid_mask) {
        device const uint4* b = (device const uint4*)(t.kids + h * KIDS);
        uint4 e[KIDS];
        EACH for (uint k = 0; k < KIDS; k++) e[k] = b[k];
        uint4 found = uint4(0u);
        bool open = false;
        EACH for (uint k = 0; k < KIDS; k++) {
            if (e[k].x == own && (e[k].z >> 24) == i && (e[k].w >> 24) == j) found = e[k];
            open = open || kid_free(t, e[k].x);
        }
        if (found.y != 0 || open) return kid_of(found);
    }
}
// a place in the table for a new child
inline uint add_kid(thread const Wave& t, uint node, uint pair, uint id, bool over) {
    uint own = node | t.C->round << NODE_BITS_;
    for (uint h = key_of(node, pair) & t.C->kid_mask;; h = (h + 1) & t.C->kid_mask) {
        for (uint k = 0; k < KIDS; k++) {
            uint at = h * KIDS + k;
            device WKid& e = t.kids[at];
            for (uint was = e.from; kid_free(t, was); was = e.from) {
                if (!acas(&e.from, was, own)) continue;
                e.id = id + 1;
                e.at[0] = (pair >> 16) << 24 | (over ? ENDED : 0);
                e.at[1] = (pair & 0xffff) << 24;
                return at;
            }
        }
    }
}
// whether the network's numbers for a board are still there
inline bool row_kept(thread const Wave& t, uint row) { return t.N->rows - row <= t.C->ring - 4 * WMAX; }
inline float frac(float x) { return x - floor(x); }

// ---------------------------------------------------------------- down the tree

inline void args_to(device uint* a, uint x, uint y) {
    a[0] = x;
    a[1] = y;
    a[2] = 1;
}
inline void wave_open(thread const Wave& t) {
    device WCount& N = *t.N;
    uint n = t.nodes[t.A->root].n;
    uint wide = min(min(t.A->width, WMAX), max(t.C->first, (uint)(t.C->share * (float)n)));
    N.rows += t.fresh->n;
    N.now += 1;
    t.fresh->now = N.now;
    t.fresh->n = 0;
    t.fresh->had = 0;
    if (n >= t.A->stop) wide = 0;
    else wide = min(wide, t.A->stop - n);
    N.full = N.nodes + wide > t.C->max_nodes || N.grown + wide > t.C->max_grown || N.acts + wide * (2 * TURNS_MAX / ACT_STEP) > t.C->max_acts ? 1 : 0;
    if (N.full != 0) wide = 0;
    N.wide = wide;
    N.waves += wide > 0 ? 1 : 0;
    N.lines_now = 0;
    N.leaves = 0;
    N.growing = 0;
    EACH for (uint l = 0; l < LEVELS; l++) {
        N.items[l] = 0;
        args_to(N.args[A_SPLIT + l], 0, 1);
        args_to(N.args[A_UP + l], 0, 1);
    }
    args_to(N.args[A_WALK], 0, 1);
    args_to(N.args[A_GROW], 0, 1);
    args_to(N.args[A_LISTS], 0, 1);
    args_to(N.args[A_LEAF], 0, 1);
    args_to(N.args[A_READ], 0, 1);
    args_to(N.args[A_FIRST], 1, 0);
    args_to(N.args[A_SECOND], H2 / 32, 0);
    args_to(N.args[A_THIRD], OUT / 24, 0);
    args_to(N.args[A_LEARN], 0, 1);
    args_to(N.args[A_BACK], 0, 1);
    if (wide == 0) return;
    device const WNode& d = t.nodes[t.A->root];
    WItem r;
    r.node = t.A->root;
    r.q = wide;
    r.at[0] = d.at[0];
    r.at[1] = d.at[1];
    r.up = NONE;
    r.x = r.y = r.way = 0;
    item_at(t, 0, 0) = r;
    t.sums[0].n = 0;
    t.sums[0].w = 0.0f;
    N.items[0] = 1;
    N.args[A_SPLIT][0] = parts_of(0);
    N.args[A_UP][0] = 1;
}

// Pairs of turns, a thread each: the child + 1 or 0, where its lists are, and how many lines of a wave may go there: one where
// there is nothing yet, 1 + cap * the lines it had, or any number where the game is over.
struct Pairs {
    vu id, k0, k1, room;
};
inline void look_up(thread const Wave& t, uint node, vu i, vu j, vb who, thread Pairs& p) {
    LANES(who) {
        WKid k = find_kid(t, node, AT(i), AT(j));
        uint at = k.at[0] & 0xffffffu;
        AT(p.id) = k.id;
        AT(p.k0) = at;
        AT(p.k1) = k.at[1] & 0xffffffu;
        AT(p.room) = at == ENDED ? 1u << 20 : (at == 0 ? 1u : 1u + (uint)(t.C->cap * (float)t.nodes[k.id - 1].n));
    }
}
// Lines go on: `many` of them by the turns `i` and `j` of position `node`, for every thread a pair of its own.
inline void go_on(thread const Wave& t, uint l, uint item, uint way, uint node, uint at0, uint at1, vu i, vu j, vu many, thread const Pairs& p, uint m) {
    vu id = p.id, k0 = p.k0, k1 = p.k1;
    vb some = many > vu(0u), over = k0 == vu(ENDED), down = some && many > vu(1u) && k0 != vu(0u) && !over && vu(l + 1) < vu((uint)LEVELS), line = some && !down;
    vu one = select(vu(0u), vu(1u), down), two = select(vu(0u), vu(1u), line), three = select(vu(0u), many - vu(1u), line && !over);
    uint n1 = simd_sum(one), n2 = simd_sum(two), n3 = simd_sum(three);
    if (n1 + n2 == 0) return;
    vu p1 = simd_prefix_exclusive_sum(one), p2 = simd_prefix_exclusive_sum(two);
    uint b1 = 0, b2 = 0;
    ONE_LANE {
        // (a list's thread groups: SIMD groups of `wave_split`, 32 at once in `wave_up` and `wave_walk`)
        if (n1 != 0) {
            b1 = more(&t.N->items[l + 1], &t.N->args[A_UP + l + 1][0], n1, 5);
            aadd(&t.N->args[A_SPLIT + l + 1][0], n1 * parts_of(l + 1));
        }
        if (n2 != 0) {
            b2 = more(&t.N->lines_now, &t.N->args[A_WALK][0], n2, 5);
            aadd(&t.N->args[A_BACK][0], ((b2 + n2 + 31) >> 5) - ((b2 + 31) >> 5));
        }
        if (n3 != 0) aadd(&t.N->met, n3);
    }
    b1 = from_one(b1);
    b2 = from_one(b2);
    LANES(down) {
        uint k = b1 + AT(p1);
        WItem c;
        c.node = AT(id) - 1;
        c.q = AT(many);
        c.at[0] = AT(k0);
        c.at[1] = AT(k1);
        c.up = item;
        c.x = at0 * ACT_STEP + AT(i);
        c.y = at1 * ACT_STEP + AT(j);
        c.way = way * 29 + (AT(i) << 5) + AT(i) + AT(j) * 5 + 1;
        item_at(t, l + 1, k) = c;
        device WSum& s = sum_at(t, ((l + 1) << ITEM_BITS) + k);
        s.n = 0;
        s.w = 0.0f;
    }
    LANES(line) {
        device WLine& L = t.lines[b2 + AT(p2)];
        L.item = item;
        L.x = at0 * ACT_STEP + AT(i);
        L.y = at1 * ACT_STEP + AT(j);
        L.node = AT(id) != 0 ? AT(id) - 1 : node;
        L.pair = AT(i) << 16 | AT(j);
        L.at[0] = AT(over) ? 0 : AT(k0);
        L.at[1] = AT(k1);
        L.many = AT(over) ? AT(many) : 1;
        L.state = AT(id) != 0 ? L_ON : L_NEW;
        L.len = 0;
        L.leaf = 0;
        L.v = 0.0f;
        L.id = 0;
    }
}

// The lists of a position, `R` turns of each a thread, and how `q` lines share them.
template <uint R>
inline void wave_split_by(thread const Wave& t, uint l, uint number, uint part, uint m) {
    device const WItem& I = item_at(t, l, number);
    uint node = I.node, q = I.q, at0 = I.at[0], at1 = I.at[1], item = (l << ITEM_BITS) + number;
    device const WNode& d = t.nodes[node];
    uint n = d.n, len[2] = {d.len & 0xffff, d.len >> 16};
    float value = d.v, un[2] = {value - t.C->fpu, -value - t.C->fpu};
    vu me = lane_numbers(m);
    vf prior[2 * R], w[2 * R];
    vu had[2 * R];
    EACH for (uint k = 0; k < 2 * R; k++) {
        uint x = k & 1, r = k >> 1;
        vu e = me + vu(32 * r);
        prior[k] = vf(-1.0f);
        w[k] = vf(0.0f);
        had[k] = vu(0u);
        uint at = (x == 0 ? at0 : at1) * ACT_STEP;
        LANES(e < vu(len[x])) {
            float4 a = as_floats(((device const uint4*)(t.acts + at))[AT(e)]);
            AT(prior[k]) = a.y;
            AT(had[k]) = as_type<uint>(a.z);
            AT(w[k]) = a.w;
        }
    }
    float c = t.C->c;
    bool given = l == 0 && t.A->first_x >= 0;
    if (!given && (q <= t.C->seq || (n < t.C->pair_n && q <= SEQ_MOST))) {
        // One after another: a line under way counts as a visit with the average of the pair of turns it took.
        if (part != 0) return;
        // One that finds no more room there is worth a loss: the next ones go elsewhere.
        vu i = vu(0u), j = vu(0u), many = vu(0u);
        Pairs p;
        p.id = p.k0 = p.k1 = vu(0u);
        p.room = vu(1u);
        for (uint k = 0; k < q; k++) {
            float c_root = c * sqrt((float)max(n + k, 1u));
            uint to[2];
            EACH for (uint x = 0; x < 2; x++) {
                float top = -1e30f;
                vf u[R];
                EACH for (uint r = 0; r < R; r++) {
                    uint a = 2 * r + x;
                    vf lines = to_f(had[a]);
                    u[r] = select(select(vf(un[x]), w[a] / lines, had[a] > vu(0u)) + vf(c_root) * prior[a] / (vf(1.0f) + lines), vf(-1e30f), prior[a] < vf(0.0f));
                    top = max(top, simd_max(u[r]));
                }
                to[x] = NONE;
                EACH for (uint r = 0; r < R; r++) to[x] = min(to[x], simd_min(select(vu(NONE), me + vu(32 * r), u[r] == vf(top))));
            }
            // (the threads before this one hold the picks before it: one of them has the same pair already, or this one is new)
            vb same = i == vu(to[0]) && j == vu(to[1]) && many > vu(0u);
            bool again = lanes_any(same);
            many = select(many, many + vu(1u), same);
            vb mine = me == vu(k);
            i = select(i, vu(to[0]), mine);
            j = select(j, vu(to[1]), mine);
            many = select(many, vu(again ? 0u : 1u), mine);
            if (!again) look_up(t, node, i, j, mine, p);
            if (k + 1 == q) break;
            WKid kid = find_kid(t, node, to[0], to[1]);
            bool there = false, full = lanes_any(i == vu(to[0]) && j == vu(to[1]) && many >= p.room);
            float mean = 0.0f;
            if (kid.id != 0) {
                device const WNode& s = t.nodes[kid.id - 1];
                there = s.state != W_AWAY;
                mean = (s.v + s.w) / (float)(1 + s.n);
            }
            EACH for (uint x = 0; x < 2; x++) {
                EACH for (uint r = 0; r < R; r++) {
                    uint a = 2 * r + x;
                    vb one = me + vu(32 * r) == vu(to[x]);
                    vf own = select(vf(un[x]), w[a] / to_f(had[a]), had[a] > vu(0u));
                    w[a] = select(w[a], w[a] + (full ? vf(-1.0f) : (there ? vf(x == 0 ? mean : -mean) : own)), one);
                    had[a] = select(had[a], had[a] + vu(1u), one);
                }
            }
        }
        vu over = select(vu(0u), many - p.room, many > p.room);
        uint lost = simd_sum(over);
        ONE_LANE if (lost != 0) aadd(&t.N->capped, lost);
        go_on(t, l, item, I.way, node, at0, at1, i, j, many - over, p, m);
        return;
    }
    // All at once: each fighter's turns get the lines that they would one after another, with their averages as they are, but for
    // the slow growth of the root of n; and none more than 1 + cap * the lines it had. (Where the averages of turns that had
    // thousands of lines change by a hair, one of them would get the whole wave otherwise, and so on down to a position with a
    // few lines, where next to all of them would end.) Then the two fighters' lines are put together so that each turn of the one
    // meets the turns of the other in proportion.
    float c_root = c * sqrt((float)max(n, 1u) + 0.5f * (float)q), most = (float)q;
    vf worth[2 * R], pull[2 * R], room[2 * R], add[2 * R];
    uint got[2];
    float salt = 0.754878f * (float)((t.N->now + I.way) & 1023);
    EACH for (uint x = 0; x < 2; x++) {
        float lo = -1e30f, up = -1e30f, least = 1e30f;
        EACH for (uint r = 0; r < R; r++) {
            uint a = 2 * r + x;
            vb in = prior[a] >= vf(0.0f);
            vf lines = to_f(had[a]);
            worth[a] = select(vf(-1e20f), select(vf(un[x]), w[a] / lines, had[a] > vu(0u)), in);
            pull[a] = select(vf(0.0f), vf(c_root) * prior[a], in);
            room[a] = select(vf(0.0f), clamp(floor(vf(1.0f) + vf(t.C->cap) * lines), 0.0f, most), in);
            lo = max(lo, simd_max(worth[a] + pull[a] / (lines + vf(most))));
            up = max(up, simd_max(worth[a] + pull[a] / (lines + vf(1.0f))));
            least = min(least, -simd_max(select(vf(-1e30f), vf(0.0f) - worth[a] - pull[a] / (lines + room[a]), in)));
        }
        // how many lines all turns get until none is worth more than `level`
#define UNTIL(level, a) select(min_of(floor(pull[a] / (vf(level) - worth[a])) - to_f(had[a]), room[a]), room[a], vf(level) <= worth[a])
        // (more than q lines above `lo`, no more than q above `over`)
        float over = up + 1.0f;
        for (uint k = 0; k < 16; k++) {
            float mid = k == 0 ? lo : (k == 1 ? up : 0.5f * (lo + up));
            uint sum = 0;
            EACH for (uint r = 0; r < R; r++) sum += simd_sum(vu(UNTIL(mid, 2 * r + x)));
            if (k == 0) {
                if (sum > q) continue;
                up = lo;  // (their rooms are full before)
                lo = least;
            } else if (sum > q) {
                lo = mid;
                continue;
            }
            over = up = mid;
            if (q - sum <= 1) break;
        }
        // and the rest goes to those that come next, in proportion
        uint sum = 0, next = 0;
        EACH for (uint r = 0; r < R; r++) {
            add[2 * r + x] = UNTIL(over, 2 * r + x);
            sum += simd_sum(vu(add[2 * r + x]));
            next += simd_sum(vu(UNTIL(lo, 2 * r + x)));
        }
        if (sum < q && next > sum) {
            float part = min((float)(q - sum) / (float)(next - sum), 1.0f), off = frac(salt);
            uint at = 0;
            EACH for (uint r = 0; r < R; r++) {
                vu more = vu(UNTIL(lo, 2 * r + x) - add[2 * r + x]), from = simd_prefix_exclusive_sum(more) + vu(at);
                at += simd_sum(more);
                add[2 * r + x] = add[2 * r + x] + floor(to_f(from + more) * vf(part) + vf(off)) - floor(to_f(from) * vf(part) + vf(off));
            }
            sum = 0;
            EACH for (uint r = 0; r < R; r++) sum += simd_sum(vu(add[2 * r + x]));
        }
#undef UNTIL
        got[x] = max(sum, 1u);
    }
    if (given) {
        // the first turn of one fighter is given, the other's come in the shares they had
        uint x = (uint)t.A->first_x, o = 1 - x;
        float at = frac(0.618034f * (float)(t.N->now & 1023));
        EACH for (uint r = 0; r < R; r++) {
            add[2 * r + x] = select(vf(0.0f), vf(most), me + vu(32 * r) == vu(t.A->first_turn));
            vu e = me + vu(32 * r);
            add[2 * r + o] = vf(0.0f);
            LANES(e < vu(len[o])) AT(add[2 * r + o]) = floor(most * t.C->odds[AT(e) + 1] + at) - floor(most * t.C->odds[AT(e)] + at);
        }
        got[0] = got[1] = q;
        uint sum = 0;
        EACH for (uint r = 0; r < R; r++) sum += simd_sum(vu(add[2 * r + o]));
        got[o] = max(sum, 1u);
    }
    vf before[R];
    float all = (float)got[1];
    {
        uint sum = 0;
        EACH for (uint r = 0; r < R; r++) {
            vu a = vu(add[2 * r + 1]);
            before[r] = to_f(simd_prefix_exclusive_sum(a) + vu(sum));
            sum += simd_sum(a);
        }
    }
    uint parts = parts_of(l), row = 0;
    EACH for (uint r = 0; r < R; r++) {
        uint left = LANE_BITS(add[2 * r] > vf(0.0f));
        while (left != 0) {
            uint i = ctz(left);
            left &= left - 1;
            if ((row++ & (parts - 1)) != part) continue;
            float lines = share_out(add[2 * r], i), off = frac(0.618034f * (float)i + salt);
            vu many[R];
            Pairs p[R];
            uint lost = 0;
            EACH for (uint s = 0; s < R; s++) {
                vf a = vf(lines) * before[s] / vf(all) + vf(off), b = vf(lines) * (before[s] + add[2 * s + 1]) / vf(all) + vf(off);
                many[s] = vu(floor(b) - floor(a));
                p[s].id = p[s].k0 = p[s].k1 = vu(0u);
                p[s].room = vu(1u);
                if (!lanes_any(many[s] > vu(0u))) continue;
                look_up(t, node, vu(32 * r + i), me + vu(32 * s), many[s] > vu(0u), p[s]);
                lost += simd_sum(select(vu(0u), many[s] - p[s].room, many[s] > p[s].room));
            }
            if (lost != 0) {
                // some have no room for all that would come: the others that were tried before take them, the first ones first
                uint at = 0;
                EACH for (uint s = 0; s < R; s++) {
                    vb tried = had[2 * s + 1] > vu(0u);
                    look_up(t, node, vu(32 * r + i), me + vu(32 * s), tried && many[s] == vu(0u), p[s]);
                    vu more = select(vu(0u), p[s].room - many[s], many[s] < p[s].room && (tried || many[s] > vu(0u)));
                    more = select(more, vu(lost), more > vu(lost));
                    vu from = simd_prefix_exclusive_sum(more) + vu(at);
                    at += simd_sum(more);
                    many[s] = select(many[s], p[s].room, many[s] > p[s].room) + select(vu(0u), select(more, vu(lost) - from, from + more > vu(lost)), from < vu(lost));
                }
                if (at < lost) ONE_LANE aadd(&t.N->capped, lost - at);
            }
            EACH for (uint s = 0; s < R; s++) go_on(t, l, item, I.way, node, at0, at1, vu(32 * r + i), me + vu(32 * s), many[s], p[s], m);
        }
    }
}
// `g`: the SIMD group, `m`: the thread's number in it
inline void wave_split(thread const Wave& t, uint l, uint g, uint m) {
    uint number = g >> (l == 0 ? 3 : (l == 1 ? 2 : (l == 2 ? 1 : 0))), part = g & (parts_of(l) - 1);
    if (number >= t.N->items[l]) return;
    uint len = t.nodes[item_at(t, l, number).node].len;
    if (max(len & 0xffff, len >> 16) <= 32) wave_split_by<1>(t, l, number, part, m);
    else wave_split_by<TURNS_MAX / 32>(t, l, number, part, m);
}

// The best turn of a list for one more line. The turns stand by their share, and all but a few before the last one that was tried
// have been tried too, so nobody looks further than the eight turns where that ends.
struct Best {
    float top;
    uint at;
};
inline void better(thread Best& b, uint4 e, uint i, uint len, float c_root, float unseen) {
    float n = (float)e.z, u = (e.z > 0 ? as_type<float>(e.w) / n : unseen) + c_root * as_type<float>(e.y) / (1.0f + n);
    if (i < len && u > b.top) {
        b.top = u;
        b.at = i;
    }
}
inline void wave_walk(thread const Wave& t, uint me) {
    if (me >= t.N->lines_now) return;
    device WLine& L = t.lines[me];
    uint state = L.state;
    device WStep* tail = t.tails + me * TAIL;
    uint node = L.node, at0 = L.at[0], at1 = L.at[1], len = 0;
    float v = 0.0f;
    while (state == L_ON) {
        device const WNode& d = t.nodes[node];
        if (at0 == 0) {
            // (no lists: the game ends here, its answer is not there yet, or this is the second line that comes)
            uint s = d.state;
            v = d.v;
            state = s == W_AWAY ? L_STOP : (s != W_READY ? L_VALUE : (row_kept(t, d.at[0]) && row_kept(t, d.at[1]) ? L_GROW : L_AGAIN));
            break;
        }
        device const uint4 *a = (device const uint4*)(t.acts + at0 * ACT_STEP), *b = (device const uint4*)(t.acts + at1 * ACT_STEP);
        uint4 head = *(device const uint4*)&d;
        uint n = 0, len0 = 0, len1 = 0;
        float w = 0.0f, own = 0.0f, c_root = 0.0f;
        Best x = {-1e30f, 0u}, y = {-1e30f, 0u};
        bool on0 = true, on1 = true;
        // (eight turns of each list are asked for together with the position: most lines need no more)
        for (uint from = 0; on0 || on1; from += 8) {
            uint4 p[8], q[8];
            EACH for (uint k = 0; k < 8; k++) p[k] = a[from + k];
            EACH for (uint k = 0; k < 8; k++) q[k] = b[from + k];
            if (from == 0) {
                n = head.x;
                w = as_type<float>(head.y);
                own = as_type<float>(head.z);
                len0 = head.w & 0xffff;
                len1 = head.w >> 16;
                c_root = t.C->c * sqrt((float)max(n, 1u));
            }
            if (on0) EACH for (uint k = 0; k < 8; k++) better(x, p[k], from + k, len0, c_root, own - t.C->fpu);
            if (on1) EACH for (uint k = 0; k < 8; k++) better(y, q[k], from + k, len1, c_root, -own - t.C->fpu);
            on0 = on0 && p[7].z > 0 && from + 8 < len0;
            on1 = on1 && q[7].z > 0 && from + 8 < len1;
        }
        if (len >= TAIL - 1) {
            v = (own + w) / (float)(1 + n);
            state = L_VALUE;
            break;
        }
        WStep s;
        s.node = node;
        s.x = at0 * ACT_STEP + x.at;
        s.y = at1 * ACT_STEP + y.at;
        tail[len++] = s;
        WKid k = find_kid(t, node, x.at, y.at);
        if (k.id == 0) {
            L.pair = x.at << 16 | y.at;
            state = L_NEW;
            break;
        }
        node = k.id - 1;
        at0 = k.at[0] & 0xffffffu;
        if (at0 == ENDED) at0 = 0;
        at1 = k.at[1] & 0xffffffu;
    }
    L.node = node;
    L.state = state;
    L.len = len;
    L.v = v;
    if (state == L_NEW || state == L_GROW || state == L_AGAIN) {
        uint k = more(&t.N->leaves, &t.N->args[A_LEAF][0], 1, 5);
        aadd(&t.N->args[A_READ][0], ((2 * k + 33) >> 5) - ((2 * k + 31) >> 5));
        t.leaf[k] = me;
        L.leaf = k + 1;
    }
    if (state == L_GROW) {
        uint k = more(&t.N->growing, &t.N->args[A_GROW][0], 1, 5);
        aadd(&t.N->args[A_LISTS][0], 2);
        t.grow[k] = me;
    }
    if (state == L_STOP) aadd(&t.N->stopped, 1);
    if (len > 0) aadd(&t.N->steps, len);
}

// ---------------------------------------------------------------- new positions

// the turns `pair` of a position with lists
inline void codes_of(thread const Wave& t, uint node, uint pair, thread uint* code) {
    code[0] = t.acts[t.nodes[node].at[0] * ACT_STEP + (pair >> 16)].code;
    code[1] = t.acts[t.nodes[node].at[1] * ACT_STEP + (pair & 0xffff)].code;
}
// a position where a second line comes gets a place in the store, and the game is played on to it from the one before
inline void wave_grow(thread const Wave& t, thread const World& c, uint k) {
    if (k >= t.N->growing) return;
    uint node = t.lines[t.grow[k]].node;
    device WNode& d = t.nodes[node];
    if (d.parent == NONE) return;  // (the first one of all is there)
    uint code[2], g = aadd(&t.N->grown, 1);
    codes_of(t, d.parent, d.pair, code);
    step(c, t.pos[t.nodes[d.parent].grown - 1], t.pos[g], code[0], code[1]);
    d.grown = g + 1;
}
// the place of a list of `len` turns: a thread group in `wave_lists`
inline void lists_at(thread const Wave& t, uint node, uint x, uint at, uint len) {
    device WNode& d = t.nodes[node];
    d.at[x] = at;
    aadd(&d.len, x == 0 ? len : len << 16);
    if (d.place != NONE) t.kids[d.place].at[x] |= at;
}
// The turns are played: a line's new position is the first that comes after the one that just got its lists, or the one its
// turns lead to.
inline void wave_leaf(thread const Wave& t, thread const World& c, uint k) {
    if (k >= t.N->leaves) return;
    uint me = t.leaf[k];
    device WLine& L = t.lines[me];
    uint node = L.node, pair = L.pair, id = node, state = L.state, code[2];
    if (state == L_GROW) {
        pair = 0;
        WStep s;
        s.node = node;
        s.x = t.nodes[node].at[0] * ACT_STEP;
        s.y = t.nodes[node].at[1] * ACT_STEP;
        // (there is room: a tail of `TAIL` ends before)
        t.tails[me * TAIL + L.len] = s;
        L.len += 1;
    }
    if (state == L_AGAIN) {
        // (the network's numbers for this position are gone: it is read once more)
        node = t.nodes[id].parent;
        pair = t.nodes[id].pair;
    } else {
        id = aadd(&t.N->nodes, 1);
    }
    codes_of(t, node, pair, code);
    uint how = step(c, t.pos[t.nodes[node].grown - 1], t.leaf_pos[k], code[0], code[1]);
    uint result = how & 255;
    if ((how & 256) != 0) aadd(&t.N->bad, 1);
    if (state != L_AGAIN) {
        WNode d;
        d.n = 0;
        d.w = 0.0f;
        d.v = outcome_of(result);
        d.len = 0;
        d.parent = node;
        d.pair = pair;
        d.at[0] = d.at[1] = 0;
        d.place = add_kid(t, node, pair, id, result != 0);
        d.grown = 0;
        d.state = result;
        d.spare = 0;
        t.nodes[id] = d;
    }
    L.id = id;
    L.v = outcome_of(result);
    t.leaf_row[2 * k] = result != 0 ? NONE : 0u;
}
// One fighter's sight of a new position: what the network is told, and whether it was told the same before. `v`: twice the
// position's place, and the fighter.
inline void wave_read(thread const Wave& t, thread const World& c, uint v, device ushort* idx, device float* val, device ushort* cnt) {
    uint k = v >> 1;
    if (k >= t.N->leaves || t.nodes[t.lines[t.leaf[k]].id].state != W_READY) return;
    Out o = inputs_at(idx + v * CAPIN, val + v * CAPIN, true);
    o.name.a += SALT;
    cnt[v] = (ushort)encode(c, t.leaf_pos[k], (int)(v & 1), o);
    WBoard b = t.boards[o.name.a & t.C->known_mask];
    t.seen[v].a = o.name.a;
    t.seen[v].b = o.name.b;
    if (b.now != 0 && b.a == o.name.a && b.b == o.name.b && row_kept(t, b.row)) {
        t.leaf_row[v] = b.row;
        aadd(&t.fresh->had, 1);
        return;
    }
    uint row = more(&t.fresh->n, &t.N->args[A_LEARN][0], 1, 5);
    if ((row & 3) == 0) aadd(&t.N->args[A_FIRST][1], 1);
    if ((row & 15) == 0) {
        aadd(&t.N->args[A_SECOND][1], 1);
        aadd(&t.N->args[A_THIRD][1], 1);
    }
    t.seen[row].view = v;
    t.leaf_row[v] = t.N->rows + row;
}
// The network's numbers for a new board are kept. (Of several that want the same place in the table one gets it, the first.)
inline void wave_learn(thread const Wave& t, device const float* out, uint r) {
    if (r >= t.fresh->n) return;
    uint v = t.seen[r].view, row = t.N->rows + r;
    row_put(t.rows + (size_t)(row & (t.C->ring - 1)) * OUT, out + r * OUT);
    device WBoard& b = t.boards[t.seen[v].a & t.C->known_mask];
    if (aswap(&b.now, t.N->now) == t.N->now) return;
    b.a = t.seen[v].a;
    b.b = t.seen[v].b;
    b.row = row;
}

// ---------------------------------------------------------------- and back

inline void count_at(thread const Wave& t, uint x, uint y, uint n, float w) {
    aadd(&t.acts[x].n, n);
    faddd(&t.acts[x].w, w);
    aadd(&t.acts[y].n, n);
    faddd(&t.acts[y].w, -w);
}
inline void wave_back(thread const Wave& t, uint me) {
    if (me >= t.N->lines_now) return;
    device WLine& L = t.lines[me];
    uint state = L.state;
    if (state == L_STOP) return;
    float v = L.v;
    if (L.leaf != 0) {
        device WNode& d = t.nodes[L.id];
        if (d.state == W_READY) {
            device const uint* r = t.leaf_row + 2 * (L.leaf - 1);
            uint a = r[0], b = r[1];
            v = tanh((row_score(t.rows + (size_t)(a & (t.C->ring - 1)) * OUT) - row_score(t.rows + (size_t)(b & (t.C->ring - 1)) * OUT)) * 0.5f);
            d.v = v;
            d.at[0] = a;
            d.at[1] = b;
        }
        if (state == L_AGAIN) aadd(&t.N->again, 1);
    }
    if (L.item == NONE) return;  // (the first position of all)
    device const WStep* tail = t.tails + me * TAIL;
    uint len = L.len, n = L.many;
    float w = v * (float)n;
    count_at(t, L.x, L.y, n, w);
    for (uint k = 0; k < len; k++) {
        WStep s = tail[k];
        aadd(&t.nodes[s.node].n, n);
        faddd(&t.nodes[s.node].w, w);
        count_at(t, s.x, s.y, n, w);
    }
    device WSum& s = sum_at(t, L.item);
    aadd(&s.n, n);
    faddd(&s.w, w);
    amax(&t.N->deep, len + (L.item >> ITEM_BITS) + 1);
}
inline void wave_up(thread const Wave& t, uint l, uint i) {
    if (i >= t.N->items[l]) return;
    device const WItem& I = item_at(t, l, i);
    WSum s = sum_at(t, (l << ITEM_BITS) + i);
    if (s.n == 0) return;
    device WNode& d = t.nodes[I.node];
    d.n += s.n;
    d.w += s.w;
    if (I.up == NONE) {
        t.N->lines += s.n;
        return;
    }
    count_at(t, I.x, I.y, s.n, s.w);
    device WSum& up = sum_at(t, I.up);
    aadd(&up.n, s.n);
    faddd(&up.w, s.w);
}
#define WAVE constant WCfg& C [[buffer(10)]], constant WAsk& A [[buffer(30)]], device WCount& N [[buffer(11)]], device WNode* nodes [[buffer(15)]], device GPos* pos [[buffer(14)]], device GAct* acts [[buffer(16)]], device WKid* kids [[buffer(17)]], device WBoard* boards [[buffer(18)]], device GRow* rows [[buffer(19)]], FRESH, device char* scratch [[buffer(20)]]
#define THE_WAVE Wave t; t.C = &C; t.A = &A; t.N = &N; t.nodes = nodes; t.pos = pos; t.acts = acts; t.kids = kids; t.boards = boards; t.rows = rows; t.fresh = fresh; t.seen = seen; \
    t.items = (device WItem*)(scratch + SC_ITEMS); t.sums = (device WSum*)(scratch + SC_SUMS); t.lines = (device WLine*)(scratch + SC_LINES); t.tails = (device WStep*)(scratch + SC_TAILS); t.leaf = (device uint*)(scratch + SC_LEAF); \
    t.grow = (device uint*)(scratch + SC_GROW); t.leaf_pos = (device GPos*)(scratch + SC_POS); t.leaf_row = (device uint*)(scratch + SC_ROW)
kernel void w_open(WAVE) { THE_WAVE; wave_open(t); }
kernel void w_split(WAVE, uint g [[threadgroup_position_in_grid]], uint m [[thread_index_in_simdgroup]]) { THE_WAVE; wave_split(t, A.level, g, m); }
kernel void w_walk(WAVE, uint i [[thread_position_in_grid]]) { THE_WAVE; wave_walk(t, i); }
kernel void w_grow(TABLES, WAVE, uint i [[thread_position_in_grid]]) { THE_WAVE; WORLD; wave_grow(t, c, i); }
kernel void w_leaf(TABLES, WAVE, uint i [[thread_position_in_grid]]) { THE_WAVE; WORLD; wave_leaf(t, c, i); }
kernel void w_read(TABLES, WAVE, device ushort* idx [[buffer(22)]], device float* val [[buffer(23)]], device ushort* cnt [[buffer(24)]], uint i [[thread_position_in_grid]]) { THE_WAVE; WORLD; wave_read(t, c, i, idx, val, cnt); }
kernel void w_learn(WAVE, device const float* out [[buffer(29)]], uint i [[thread_position_in_grid]]) { THE_WAVE; wave_learn(t, out, i); }
kernel void w_back(WAVE, uint i [[thread_position_in_grid]]) { THE_WAVE; wave_back(t, i); }
kernel void w_up(WAVE, uint i [[thread_position_in_grid]]) { THE_WAVE; wave_up(t, A.level, i); }
