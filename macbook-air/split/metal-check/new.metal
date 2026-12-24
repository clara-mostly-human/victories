#include <metal_stdlib>
#include <metal_tensor>
#include <MetalPerformancePrimitives/MetalPerformancePrimitives.h>
using namespace metal;
#define H1 512
#define H2 256
#define OUT 72
#define NV 16384
#define ROWS 700
#define KNOWN 1
#define SALT 1
#define NAMES 0
#define SIDE 0
#define WAVE_BITS 13
#define ITEM_BITS 12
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
using std::rint;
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
        // (in steps of 1/4096: a division may end in another last bit on the graphics chip. All inputs are parts of 600 or less, so
        // no two of them share a step, and none lies between two)
        uint x = (uint)(int)rint(v * 4096.0f);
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
// `z`: the network's four numbers for the thread's way of moving (`way_of`): the move alone and with each attack. All
// turns of a kind have the same share, so a thread has four shares to work out, whatever it aims at.
// `codes` and `pool`: room for the turns of the whole list and their shares, which are there for all threads when this returns, in
// the engine's order. Returns how many. As `turns` and `shares`.
inline uint way_of(uint m) { return min(m, MOVES - 1u); }
inline uint listed(thread const World& c, thread const GF& f, thread const GF& o, int x, constant GAims& aim, float4 z, float even, uint m, threadgroup uint* codes, threadgroup float* pool) {
    uint code[MOVE_TURNS];
    uint have = turns_of(c, f, o, x, aim, (int)way_of(m), code);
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

// What `wave.h` takes from the machine it runs on, as Metal has it.
// `was` becomes what is there: a plain load may go on giving an old copy.
inline bool acas(device uint* p, thread uint& was, uint v) { return atomic_compare_exchange_weak_explicit((device atomic_uint*)p, &was, v, memory_order_relaxed, memory_order_relaxed); }
inline uint aload(device uint* p) { return atomic_load_explicit((device atomic_uint*)p, memory_order_relaxed); }
inline void astore(device uint* p, uint v) { atomic_store_explicit((device atomic_uint*)p, v, memory_order_relaxed); }
// what was written before it is there for whoever reads, after a fence of their own, something written after it
#define FENCE atomic_thread_fence(mem_flags::mem_device, memory_order_seq_cst, thread_scope_device)
inline uint amax(device uint* p, uint v) { return atomic_fetch_max_explicit((device atomic_uint*)p, v, memory_order_relaxed); }
inline void faddd(device float* p, float v) { atomic_fetch_add_explicit((device atomic_float*)p, v, memory_order_relaxed); }
inline float4 as_floats(uint4 v) { return as_type<float4>(v); }
#define ONE_LANE if (simd_is_first())
inline uint from_one(uint v) { return simd_broadcast_first(v); }
// The network's numbers of a board, OUT halves: [1..68] the kinds of turn, [70] and [71] the two halves of the score, a float.
typedef half GRow;
inline void row_put(device GRow* to, device const float* from) {
    EACH for (uint i = 0; i < OUT / 4 - 1; i++) ((device packed_half4*)to)[i] = packed_half4(half4(float4(((device const packed_float4*)from)[i])));
    to[OUT - 4] = half(from[OUT - 4]);
    ((device uint*)(to + OUT - 2))[0] = as_type<uint>(from[0]);  // (a row begins on a whole word)
}
// the same from the Neural Engine's half floats
inline void row_wide(device GRow* to, device const half* from) {
    EACH for (uint i = 0; i < OUT / 4 - 1; i++) ((device packed_half4*)to)[i] = ((device const packed_half4*)from)[i];
    to[OUT - 4] = from[OUT - 4];
    ((device uint*)(to + OUT - 2))[0] = as_type<uint>(float(from[0]));
}
inline float row_score(device const GRow* r) { return as_type<float>(((device const uint*)(r + OUT - 2))[0]); }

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

// The search in waves, all of it on the graphics chip: the tree lies in memory both chips see, and the chip makes its own lines.
//
// A wave sends up to `WAsk::width` lines down from the root at once, works out the new positions they end at, and counts what
// came of them; then the next one begins. Nobody but the chip has to do anything for that. A step over many things at once costs
// some 15 microseconds before it does any work, so there are few of them:
//   wave_late, _mend     a board         what the Neural Engine said since then
//   wave_split           a SIMD group    how many lines the wave has; then positions that several lines came to, one after another
//                                        out of one queue: how many of them go on to each of the positions after it, which join it
//   wave_walk            a line          on by itself to the end of its way
//   wave_grow, _lists    a position      where a second line comes to: its place in the store, its lists of turns
//   wave_leaf, _read     a new position  the turns played; the board as each fighter sees it, and whether the network knows it
//   wave_send            a board         some of the new boards go to the Neural Engine
//   (the network, for the other boards that are new)
//   wave_back            a line          the network's numbers are kept; its result, counted at all the positions it went by
// The tree has no crossings, so in a wave a position is met by one item of the queue or by one line of `wave_walk` and by nothing
// else: what is read there needs no lock, and only the sums on the way back do.
//
// Most new positions are never seen again. So a position gets its lists of turns, by far the largest part of it, only when a
// second line comes there; until then it says where the network's numbers for its two boards are (`rows`).
//
// A line whose board is still with the Neural Engine does not wait, nor does anybody for it: it counts at once with the average
// of the position before it, and what the board is worth more or less than that is added all the way up when it is known
// (`wave_late`, `wave_mend`). Its position is `W_AWAY` until then, and lines that come there meanwhile are dropped.
//
// Threads of one step that hear from each other do it by atomics alone, with `FENCE` between what is said and the word that it is.

#define TAIL 48          /* positions a line goes by itself, at most */
#define WMAX (1u << WAVE_BITS) /* most lines of a wave */
#define ITEMS (4 * WMAX) /* positions of a wave where several lines come to, at most */
#define ITEMS_LEFT 8192  /* kept free: every SIMD group may be about to add 32 */
#define TODO (2 * ITEMS) /* places in the queue: a position with many lines has several, one for each part of its work */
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
#define W_AWAY 4         /* a board of it is with the Neural Engine; `spare` boards */

struct WKid {
    uint from, id;      // the position | the round << NODE_BITS_; the child + 1
    uint at[2];         // where the child's lists are, 0: it has none, ENDED: the game is over there | the pair's turn << 24
};
#define ENDED 0xffffffu
struct WBoard {         // a board the network was asked about: its name, the wave that wrote it, where its numbers are
    uint a, b, now, row;
};
// The Neural Engine has a queue of its own: `PLACES_` places of `PLACE_VIEWS` boards each. A wave fills the ones it is given, and
// takes the answers out of the ones that are done.
#define PLACE_BITS 9
#define PLACE_VIEWS (1u << PLACE_BITS)
#define PLACES_ 32
#define PLACES_MOST 8    /* of a wave, to fill or to empty */
struct WAway {          // a board there: whose it is, where its numbers will be, its name
    uint node, row, a, b;
};
#define AWAY_ROW 0x80000000u /* `leaf_row`: the board's number among those that went away, not a row */
#define FRESH_ROW 0x40000000u /* its number among those that are new to the network */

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
struct WSum {           // of an item: the lines that came back and their results, and how many parts and ways on are not done yet
    uint n;
    float w;
    uint left, spare;
};

struct WCfg {
    float c, fpu, even, cap;      // `cap`: a turn gets at most 1 + cap * lines-so-far of a wave,
    float share;                  // a wave has at most this part of the lines so far
    uint first;                   // and at least so many
    uint pair_n, seq;             // positions with fewer lines, and any with no more than `seq` of this wave, pick one after another
    uint max_nodes, max_grown, max_acts, ring;  // ring: boards whose numbers are kept, a power of two
    uint known_mask, kid_mask, round;
    float grow;                   // and the position after a pair of turns at most 1 + grow * lines-so-far
    float odds[TURNS_MAX + 1];    // with `WAsk::first_x`: the other fighter's turns' shares, added up
};
// what a hand-over says (slot 30)
struct WAsk {
    uint value;                   // 0 (the network's kernels look here)
    uint width, stop, root;       // lines at most; none once so many went through the root
    int first_x;                  // the fighter whose first turn is given, -1 none
    uint first_turn;
    uint level;                   // (of `wave_send` and `wave_late`: which of the places)
    uint now;                     // the wave's number, not that of the one before
    uint away, late;              // the Neural Engine's places to fill, and to empty
    uint x_row, y_row;            // numbers from one board to the next there, in and out
    uint into[PLACES_MOST], from[PLACES_MOST];
};
#define A_WALK 0
#define A_LISTS 1
#define A_LEAF 2
#define A_FIRST 3
#define A_SECOND 4
#define A_THIRD 5
#define A_BACK 6
#define A_ALL 8
struct WCount {
    // the store
    uint nodes, grown, acts, rows;       // `rows`: boards the network has read since the start; the last `ring` of them are there
    // what the search did since the tree was planted
    uint lines, waves, full, bad;        // full: 1, the store had no room for the next wave
    uint stopped, met, capped, deep;     // lines dropped at a position that is away; those that ended where another did; over the limit; the longest way of one alone
    uint steps, alone, grows, again;     // steps by lines alone; lines that went alone; positions that got their lists; boards read twice
    // the wave: its number, how many were ever begun, the lines it was to have, and what came of them
    uint now, begun, wide, lines_now, leaves, growing;
    uint away, may, gone;                // boards that would go to the Neural Engine, that may; all that ever went
    uint items, head, tail, busy;        // positions with several lines; the queue: taken, put in, put in and not done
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
    device WAway* away;        // PLACE_VIEWS a place of the Neural Engine
    device uint* filled;       // boards there
    // of the wave
    device WItem* items;
    device WSum* sums;
    device uint* todo;         // the queue (`TODO_OF`)
    device WLine* lines;
    device WStep* tails;       // TAIL a line
    device uint* leaf;         // the line of each new position
    device uint* grow;         // the line of each position that gets its lists
    device GPos* leaf_pos;
    device uint* leaf_row;     // two a new position: the board's number
    device uint* away_view;    // the view of each board that goes to the Neural Engine
};
// bytes of the wave's own memory, and where each part of it begins
#define SC_ITEMS 0
#define SC_SUMS (SC_ITEMS + ITEMS * sizeof(WItem))
#define SC_TODO (SC_SUMS + ITEMS * sizeof(WSum))
#define SC_LINES (SC_TODO + TODO * sizeof(uint))
#define SC_TAILS (SC_LINES + WMAX * sizeof(WLine))
#define SC_LEAF (SC_TAILS + WMAX * TAIL * sizeof(WStep))
#define SC_GROW (SC_LEAF + WMAX * sizeof(uint))
#define SC_POS (SC_GROW + WMAX * sizeof(uint))
#define SC_ROW (SC_POS + WMAX * sizeof(GPos))
#define SC_AWAY (SC_ROW + 2 * WMAX * sizeof(uint))
#define SC_ALL (SC_AWAY + PLACES_MOST * PLACE_VIEWS * sizeof(uint))

// `total` more in a list whose kernel takes 1 << `by` of them a thread group: where they go
inline uint more(device uint* count, device uint* groups, uint total, uint by) {
    uint base = aadd(count, total), all = (1u << by) - 1;
    uint g = ((base + total + all) >> by) - ((base + all) >> by);
    if (g != 0) aadd(groups, g);
    return base;
}
// SIMD groups that work on a position with `q` lines: where there are many there are many pairs of turns to go through
inline uint parts_of(uint q) { return q >= 1024 ? 8 : (q >= 256 ? 4 : (q >= 96 ? 2 : 1)); }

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
            for (uint was = e.from; kid_free(t, was);) {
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
// A line's result, in whole 4096ths: sums of some thousands of them are exact, so they don't hang on the order the threads add in.
inline float whole(float v) { return floor(v * 4096.0f + 0.5f) * (1.0f / 4096.0f); }

// ---------------------------------------------------------------- down the tree

inline void args_to(device uint* a, uint x, uint y) {
    a[0] = x;
    a[1] = y;
    a[2] = 1;
}
// An item: written by one SIMD group, read by another of the same step.
inline void put_item(thread const Wave& t, uint k, thread const WItem& c, uint parts) {
    device uint* to = (device uint*)(t.items + k);
    thread const uint* from = (thread const uint*)&c;
    EACH for (uint i = 0; i < 8; i++) astore(to + i, from[i]);
    device uint* s = (device uint*)(t.sums + k);
    astore(s, 0);
    astore(s + 1, 0);
    astore(s + 2, parts);
}
inline WItem get_item(thread const Wave& t, uint k) {
    WItem c;
    device uint* from = (device uint*)(t.items + k);
    thread uint* to = (thread uint*)&c;
    EACH for (uint i = 0; i < 8; i++) to[i] = aload(from + i);
    return c;
}
#define TODO_OF(item, part) ((item) << 3 | (part) | 0x80000000u) /* (0: the place in the queue is empty) */
inline void wave_open(thread const Wave& t) {
    device WCount& N = *t.N;
    // (the queue is empty but after a wave that broke)
    if (aload(&N.busy) != 0) for (uint k = 0, all = min(aload(&N.tail), (uint)TODO); k < all; k++) astore(t.todo + k, 0);
    N.begun += 1;
    uint n = t.nodes[t.A->root].n;
    uint wide = min(min(t.A->width, WMAX), max(t.C->first, (uint)(t.C->share * (float)n)));
    N.rows += t.fresh->n + min(N.away, N.may);
    N.away = 0;
    N.may = min(t.A->away, (uint)PLACES_MOST) * PLACE_VIEWS;
    EACH for (uint k = 0; k < PLACES_MOST; k++)
        if (k < t.A->away) t.filled[t.A->into[k]] = 0;
    t.fresh->now = t.A->now;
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
    args_to(N.args[A_WALK], 0, 1);
    args_to(N.args[A_LISTS], 0, 1);
    args_to(N.args[A_LEAF], 0, 1);
    args_to(N.args[A_FIRST], 1, 0);
    args_to(N.args[A_SECOND], H2 / 32, 0);
    args_to(N.args[A_THIRD], OUT / 24, 0);
    args_to(N.args[A_BACK], 0, 1);
    uint parts = wide == 0 ? 0 : parts_of(wide);
    if (wide != 0) {
        device const WNode& d = t.nodes[t.A->root];
        WItem r;
        r.node = t.A->root;
        r.q = wide;
        r.at[0] = d.at[0];
        r.at[1] = d.at[1];
        r.up = NONE;
        r.x = r.y = r.way = 0;
        put_item(t, 0, r, parts);
        for (uint k = 0; k < parts; k++) astore(t.todo + k, TODO_OF(0, k));
    }
    astore(&N.items, 1);
    astore(&N.head, 0);
    astore(&N.tail, parts);
    astore(&N.busy, parts);
    // (the other SIMD groups of this step wait for this word)
    FENCE;
    astore(&N.now, t.A->now);
}
// For one thread of a SIMD group: takes the next part of an item out of the queue, NONE: there will be no more. Who has waited long
// goes too; those that put something in come back for it themselves.
inline uint next_todo(thread const Wave& t) {
    device WCount& N = *t.N;
    for (uint idle = 0; idle < 4096;) {
        if (aload(&N.now) != t.A->now) {
            idle++;
            continue;
        }
        FENCE;
        uint k = aload(&N.head);
        if (k < aload(&N.tail)) {
            if (!acas(&N.head, k, k + 1)) continue;
            // (whoever put it in may still be writing it)
            uint w = aload(t.todo + k);
            while (w == 0) w = aload(t.todo + k);
            FENCE;
            astore(t.todo + k, 0);
            return w & 0x7fffffffu;
        }
        if (aload(&N.busy) == 0) return NONE;
        idle++;
    }
    return NONE;
}
inline void count_at(thread const Wave& t, uint x, uint y, uint n, float w) {
    aadd(&t.acts[x].n, n);
    faddd(&t.acts[x].w, w);
    aadd(&t.acts[y].n, n);
    faddd(&t.acts[y].w, -w);
}
// Something of an item is done: a part of its work, or a way on, from which `n` lines came back with the results `w`. Who was the last
// counts what came back at the item's position, and goes on to the item before it.
inline void part_done(thread const Wave& t, uint item, uint n, float w) {
    for (;;) {
        device WSum& s = t.sums[item];
        if (n != 0) {
            aadd(&s.n, n);
            faddd(&s.w, w);
        }
        FENCE;
        if (aadd(&s.left, ~0u) != 1) return;
        FENCE;
        n = aload(&s.n);
        w = as_type<float>(aload((device uint*)&s.w));
        WItem I = get_item(t, item);
        if (n != 0) {
            device WNode& d = t.nodes[I.node];
            d.n += n;
            d.w += w;
            if (I.up == NONE) t.N->lines += n;
            else count_at(t, I.x, I.y, n, w);
        }
        if (I.up == NONE) return;
        item = I.up;
    }
}

// Pairs of turns, a thread each: the child + 1 or 0, where its lists are, and how many lines of a wave may go there: one where
// there is nothing yet, none while its board is with the Neural Engine, 1 + grow * the lines it had, or any number where the game is over.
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
        AT(p.room) = at == ENDED ? 1u << 20 : (k.id == 0 ? 1u : (at == 0 ? (t.nodes[k.id - 1].state == W_AWAY ? 0u : 1u) : 1u + (uint)(t.C->grow * (float)t.nodes[k.id - 1].n)));
    }
}
// Lines go on: `many` of them by the turns `i` and `j` of position `node`, for every thread a pair of its own.
inline void go_on(thread const Wave& t, uint item, uint way, uint node, uint at0, uint at1, vu i, vu j, vu many, thread const Pairs& p, uint m) {
    vu id = p.id, k0 = p.k0, k1 = p.k1;
    vb some = many > vu(0u), over = k0 == vu(ENDED);
    if (!lanes_any(some)) return;
    // (without room for more items those that would go on together are one, by itself)
    uint had = 0;
    ONE_LANE had = aload(&t.N->items);
    vb down = some && many > vu(from_one(had) > ITEMS - ITEMS_LEFT ? NONE : 1u) && k0 != vu(0u) && !over;
    vb line = some && !down;
    vu one = select(vu(0u), vu(1u), down), two = select(vu(0u), vu(1u), line), three = select(vu(0u), many - vu(1u), line && !over);
    uint n1 = simd_sum(one), n2 = simd_sum(two), n3 = simd_sum(three);
    vu p1 = simd_prefix_exclusive_sum(one), p2 = simd_prefix_exclusive_sum(two);
    uint b1 = 0, b2 = 0, b3 = 0;
    vu parts = select(vu(0u), select(select(select(vu(1u), vu(2u), many >= vu(96u)), vu(4u), many >= vu(256u)), vu(8u), many >= vu(1024u)), down);
    uint n4 = n1 != 0 ? simd_sum(parts) : 0;
    vu p4 = simd_prefix_exclusive_sum(parts);
    ONE_LANE {
        aadd(&t.sums[item].left, n1 + n2);
        if (n1 != 0) {
            b1 = aadd(&t.N->items, n1);
            aadd(&t.N->busy, n4);
        }
        if (n2 != 0) {
            b2 = more(&t.N->lines_now, &t.N->args[A_WALK][0], n2, 5);
            aadd(&t.N->args[A_BACK][0], ((b2 + n2 + 31) >> 5) - ((b2 + 31) >> 5));
        }
        if (n3 != 0) aadd(&t.N->met, n3);
    }
    b1 = from_one(b1);
    b2 = from_one(b2);
    if (n1 != 0) {
        LANES(down) {
            WItem c;
            c.node = AT(id) - 1;
            c.q = AT(many);
            c.at[0] = AT(k0);
            c.at[1] = AT(k1);
            c.up = item;
            c.x = at0 * ACT_STEP + AT(i);
            c.y = at1 * ACT_STEP + AT(j);
            c.way = way * 29 + (AT(i) << 5) + AT(i) + AT(j) * 5 + 1;
            put_item(t, b1 + AT(p1), c, AT(parts));
        }
        ONE_LANE b3 = aadd(&t.N->tail, n4);
        b3 = from_one(b3);
        FENCE;
        LANES(down) {
            for (uint k = 0; k < AT(parts); k++) astore(t.todo + b3 + AT(p4) + k, TODO_OF(b1 + AT(p1), k));
        }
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
inline void wave_split_by(thread const Wave& t, uint item, thread const WItem& I, uint part, uint m) {
    uint node = I.node, q = I.q, at0 = I.at[0], at1 = I.at[1];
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
    bool given = I.up == NONE && t.A->first_x >= 0;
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
            bool there = false;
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
                    w[a] = select(w[a], w[a] + (there ? vf(x == 0 ? mean : -mean) : own), one);
                    had[a] = select(had[a], had[a] + vu(1u), one);
                }
            }
        }
        vu over = select(vu(0u), many - p.room, many > p.room);
        uint lost = simd_sum(over);
        ONE_LANE if (lost != 0) aadd(&t.N->capped, lost);
        go_on(t, item, I.way, node, at0, at1, i, j, many - over, p, m);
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
    uint parts = parts_of(q), row = 0;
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
                // some have no room for all that would come: the others that lines of this wave were meant for take them, the first ones first
                uint at = 0;
                EACH for (uint s = 0; s < R; s++) {
                    vb wanted = add[2 * s + 1] > vf(0.0f);
                    look_up(t, node, vu(32 * r + i), me + vu(32 * s), wanted && many[s] == vu(0u), p[s]);
                    vu more = select(vu(0u), p[s].room - many[s], many[s] < p[s].room && (wanted || many[s] > vu(0u)));
                    more = select(more, vu(lost), more > vu(lost));
                    vu from = simd_prefix_exclusive_sum(more) + vu(at);
                    at += simd_sum(more);
                    many[s] = select(many[s], p[s].room, many[s] > p[s].room) + select(vu(0u), select(more, vu(lost) - from, from + more > vu(lost)), from < vu(lost));
                }
                if (at < lost) ONE_LANE aadd(&t.N->capped, lost - at);
            }
            EACH for (uint s = 0; s < R; s++) go_on(t, item, I.way, node, at0, at1, vu(32 * r + i), me + vu(32 * s), many[s], p[s], m);
        }
    }
}
// `g`: the SIMD group, `m`: the thread's number in it
inline void wave_split(thread const Wave& t, uint g, uint m) {
    if (g == 0) ONE_LANE wave_open(t);
    for (;;) {
        uint e = NONE;
        ONE_LANE e = next_todo(t);
        e = from_one(e);
        if (e == NONE) return;
        uint item = e >> 3, part = e & 7;
        WItem I = get_item(t, item);
        uint len = t.nodes[I.node].len;
        if (max(len & 0xffff, len >> 16) <= 32) wave_split_by<1>(t, item, I, part, m);
        else wave_split_by<TURNS_MAX / 32>(t, item, I, part, m);
        ONE_LANE {
            part_done(t, item, 0, 0.0f);
            aadd(&t.N->busy, ~0u);
        }
    }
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
            v = whole((own + w) / (float)(1 + n));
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
        t.leaf[k] = me;
        L.leaf = k + 1;
    }
    if (state == L_GROW) {
        uint k = aadd(&t.N->growing, 1);
        aadd(&t.N->args[A_LISTS][0], 1);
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
    // (what it counts as while its boards are with the Neural Engine: the average of the one before it)
    device const WNode& b = t.nodes[node];
    L.v = state == L_AGAIN ? t.nodes[id].v : (result != 0 ? outcome_of(result) : whole((b.v + b.w) / (float)(1 + b.n)));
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
    if (t.N->may != 0) {
        uint a = aadd(&t.N->away, 1);
        if (a < t.N->may) {
            aadd(&t.nodes[t.lines[t.leaf[k]].id].spare, 1);
            t.away_view[a] = v;
            t.leaf_row[v] = AWAY_ROW | a;
            return;
        }
    }
    uint row = aadd(&t.fresh->n, 1);
    if ((row & 3) == 0) aadd(&t.N->args[A_FIRST][1], 1);
    if ((row & 15) == 0) {
        aadd(&t.N->args[A_SECOND][1], 1);
        aadd(&t.N->args[A_THIRD][1], 1);
    }
    t.seen[row].view = v;
    t.leaf_row[v] = FRESH_ROW | row;
}
// A board goes to the Neural Engine: where it stands there (its inputs come there, a row of numbers a board), NONE: there is none.
// `v` is its view.
inline uint wave_send(thread const Wave& t, uint a, thread uint& v) {
    if (a >= min(t.N->away, t.N->may)) return NONE;
    uint place = t.A->into[a >> PLACE_BITS], at = (place << PLACE_BITS) + (a & (PLACE_VIEWS - 1));
    v = t.away_view[a];
    WAway w;
    w.node = t.lines[t.leaf[v >> 1]].id;
    w.row = t.N->rows + t.fresh->n + a;
    w.a = t.seen[v].a;
    w.b = t.seen[v].b;
    t.away[at] = w;
    aadd(&t.filled[place], 1);
    aadd(&t.N->gone, 1);
    return at;
}
// Its answers: first all are kept, as `row_of` does it; `y`: the board's numbers.
inline bool late_at(thread const Wave& t, uint i, thread WAway& w, thread uint& at) {
    uint place = t.A->from[i >> PLACE_BITS], k = i & (PLACE_VIEWS - 1);
    at = (place << PLACE_BITS) + k;
    if (k >= t.filled[place]) return false;
    w = t.away[at];
    return true;
}
inline void wave_late(thread const Wave& t, thread const WAway& w) {
    device WBoard& b = t.boards[w.a & t.C->known_mask];
    if (aswap(&b.now, t.A->now) == t.A->now) return;
    b.a = w.a;
    b.b = w.b;
    b.row = w.row;
}
inline float value_of(thread const Wave& t, uint a, uint b) {
    return whole(tanh((row_score(t.rows + (size_t)(a & (t.C->ring - 1)) * OUT) - row_score(t.rows + (size_t)(b & (t.C->ring - 1)) * OUT)) * 0.5f));
}
// Then what a position is worth more or less than it was counted for is added to all before it.
inline void wave_mend(thread const Wave& t, uint i) {
    WAway w;
    uint at;
    if (!late_at(t, i, w, at) || aadd(&t.nodes[w.node].spare, ~0u) != 1) return;
    device WNode& d = t.nodes[w.node];
    float v = value_of(t, d.at[0], d.at[1]), more = v - d.v;
    d.v = v;
    d.state = W_READY;
    uint id = w.node, up = d.parent, pair = d.pair;
    while (id != t.A->root && up != NONE) {
        device WNode& u = t.nodes[up];
        faddd(&t.acts[u.at[0] * ACT_STEP + (pair >> 16)].w, more);
        faddd(&t.acts[u.at[1] * ACT_STEP + (pair & 0xffff)].w, -more);
        faddd(&u.w, more);
        id = up;
        up = u.parent;
        pair = u.pair;
    }
}
// ---------------------------------------------------------------- and back

// The number of a board of a new position, by what `leaf_row` has. If it was new to the network, its numbers are kept now. (Of several
// that want the same place in the table one gets it, the first.) `score`: what the network says of it.
inline uint row_of(thread const Wave& t, device const float* out, uint v, thread float& score) {
    uint r = t.leaf_row[v], first = t.N->rows;
    if ((r & AWAY_ROW) != 0) return first + t.fresh->n + (r & ~AWAY_ROW);
    if ((r & FRESH_ROW) == 0) {
        score = row_score(t.rows + (size_t)(r & (t.C->ring - 1)) * OUT);
        return r;
    }
    device const float* from = out + (size_t)(r & ~FRESH_ROW) * OUT;
    uint row = first + (r & ~FRESH_ROW);
    score = from[0];
    row_put(t.rows + (size_t)(row & (t.C->ring - 1)) * OUT, from);
    uint a = t.seen[v].a;
    device WBoard& b = t.boards[a & t.C->known_mask];
    if (aswap(&b.now, t.A->now) != t.A->now) {
        b.a = a;
        b.b = t.seen[v].b;
        b.row = row;
    }
    return row;
}
inline void wave_back(thread const Wave& t, device const float* out, uint me) {
    if (me >= t.N->lines_now) return;
    device WLine& L = t.lines[me];
    uint state = L.state;
    float v = L.v;
    if (L.leaf != 0) {
        device WNode& d = t.nodes[L.id];
        if (d.state == W_READY) {
            float score[2] = {0.0f, 0.0f};
            uint a = row_of(t, out, 2 * (L.leaf - 1), score[0]), b = row_of(t, out, 2 * (L.leaf - 1) + 1, score[1]);
            if (d.spare == 0) v = whole(tanh((score[0] - score[1]) * 0.5f));
            else d.state = W_AWAY;
            d.v = v;
            d.at[0] = a;
            d.at[1] = b;
        }
        if (state == L_AGAIN) aadd(&t.N->again, 1);
    }
    if (L.item == NONE) return;  // (the first position of all)
    device const WStep* tail = t.tails + me * TAIL;
    uint len = L.len, n = state == L_STOP ? 0 : L.many;
    float w = v * (float)n;
    if (n != 0) {
        count_at(t, L.x, L.y, n, w);
        for (uint k = 0; k < len; k++) {
            WStep s = tail[k];
            aadd(&t.nodes[s.node].n, n);
            faddd(&t.nodes[s.node].w, w);
            count_at(t, s.x, s.y, n, w);
        }
        amax(&t.N->deep, len + 1);
    }
    part_done(t, L.item, n, w);
}

// The search in waves on the graphics chip: a kernel for every step of `wave.h`, each a thin cover over the function there.
// `Ocean` (ocean.rs) has the order of the steps. Most take their number of thread groups from `WCount::args`.
#define SEA constant WCfg& cfg [[buffer(10)]], device WCount* count [[buffer(11)]], device GFresh* fresh [[buffer(12)]], device GSeen* seen [[buffer(13)]], device WNode* nodes [[buffer(14)]], device GPos* pos [[buffer(15)]], device GAct* acts [[buffer(16)]], device WKid* kids [[buffer(17)]], device char* own [[buffer(18)]], device GRow* rows [[buffer(19)]], device WBoard* boards [[buffer(20)]], device char* nine [[buffer(21)]], constant WAsk& ask [[buffer(30)]]
#define WAVE Wave t; t.C = &cfg; t.A = &ask; t.N = count; t.nodes = nodes; t.pos = pos; t.acts = acts; t.kids = kids; t.boards = boards; t.rows = rows; t.fresh = fresh; t.seen = seen; \
    t.items = (device WItem*)(own + SC_ITEMS); t.sums = (device WSum*)(own + SC_SUMS); t.todo = (device uint*)(own + SC_TODO); t.lines = (device WLine*)(own + SC_LINES); t.tails = (device WStep*)(own + SC_TAILS); \
    t.leaf = (device uint*)(own + SC_LEAF); t.grow = (device uint*)(own + SC_GROW); t.leaf_pos = (device GPos*)(own + SC_POS); t.leaf_row = (device uint*)(own + SC_ROW); t.away_view = (device uint*)(own + SC_AWAY); \
    t.filled = (device uint*)nine; t.away = (device WAway*)(nine + PLACES_ * sizeof(uint))

// the first position of all is in `pos[0]` and `nodes[0]`: it goes through the network, and gets its lists (`wave_plant` in wave.cpp)
kernel void w_plant(SEA) {
    WAVE;
    device WCount& N = *count;
    N.rows += fresh->n;
    N.now = ask.now;
    N.begun += 1;
    fresh->now = ask.now;
    fresh->n = 0;
    fresh->had = 0;
    fresh->lists = 0;
    EACH for (uint k = 0; k < A_ALL; k++) args_to(N.args[k], 0, 1);
    args_to(N.args[A_LEAF], 1, 1);
    args_to(N.args[A_FIRST], 1, 0);
    args_to(N.args[A_SECOND], H2 / 32, 0);
    args_to(N.args[A_THIRD], OUT / 24, 0);
    args_to(N.args[A_BACK], 1, 1);
    args_to(N.args[A_LISTS], 1, 1);
    N.lines_now = 1;
    N.leaves = 1;
    N.growing = 1;
    WLine L;
    L.item = NONE;
    L.x = L.y = L.node = L.pair = L.at[0] = L.at[1] = L.len = L.id = L.many = 0;
    L.state = L_GROW;
    L.leaf = 1;
    L.v = 0.0f;
    t.lines[0] = L;
    t.leaf[0] = 0;
    t.grow[0] = 0;
    t.leaf_pos[0] = pos[0];
    t.leaf_row[0] = 0;
}
// thread groups of one SIMD group each, as many as the hand-over says: the first begins the wave, then all take from the queue
kernel void w_split(SEA, uint g [[threadgroup_position_in_grid]], uint m [[thread_index_in_simdgroup]]) {
    WAVE;
    wave_split(t, g, m);
}
kernel void w_walk(SEA, uint i [[thread_position_in_grid]]) {
    WAVE;
    wave_walk(t, i);
}
// a SIMD group a position that a second line came to: its place in the store, and both fighters' lists there
kernel void w_lists(TABLES, constant GAims& aim [[buffer(9)]], SEA, uint g [[threadgroup_position_in_grid]], uint m [[thread_index_in_simdgroup]]) {
    threadgroup uint codes[TURNS_MAX];
    threadgroup float4 pool[TURNS_MAX / 4];
    threadgroup float* part = (threadgroup float*)pool;
    WORLD;
    WAVE;
    if (g >= count->growing) return;
    uint node = t.lines[t.grow[g]].node, at[2] = {nodes[node].at[0], nodes[node].at[1]};
    if (m == 0) wave_grow(t, c, g);
    threadgroup_barrier(mem_flags::mem_device);
    uint place = nodes[node].grown - 1;
    for (uint x = 0; x < 2; x++) {
        float4 z = float4(((device const packed_half4*)(rows + (size_t)(at[x] & (cfg.ring - 1)) * OUT + 1))[way_of(m)]);
        GF f = pos[place].f[x], o = pos[place].f[1 - x];
        uint total = listed(c, f, o, (int)x, aim, z, cfg.even, m, codes, part);
        uint from = simd_broadcast_first(m == 0 ? aadd(&count->acts, (total + ACT_STEP - 1) / ACT_STEP) : 0u);
        for (uint i = m; i < total; i += 32) new_act(acts[from * ACT_STEP + place_of(pool, total, i)], codes[i], part[i]);
        if (m == 0) lists_at(t, node, x, from, total);
        threadgroup_barrier(mem_flags::mem_threadgroup);
    }
}
kernel void w_leaf(TABLES, SEA, NETIN, uint i [[thread_position_in_grid]]) {
    WORLD;
    WAVE;
    wave_leaf(t, c, i);
    for (uint x = 0; x < 2; x++) wave_read(t, c, 2 * i + x, idx, val, cnt);
}
// the first position of all, as each fighter sees it
kernel void w_read(TABLES, SEA, NETIN, uint v [[thread_position_in_grid]]) {
    WORLD;
    WAVE;
    if (v < 2) wave_read(t, c, v, idx, val, cnt);
}
// Boards go to the Neural Engine: the network's own inputs, all of them, zeros too, in half floats. `level`: which of the wave's places
// this is for; slot 27 has that place's memory.
kernel void w_send(TABLES, SEA, NETIN, device half* x [[buffer(27)]], uint u [[thread_position_in_grid]]) {
    WORLD;
    WAVE;
    uint v = 0;
    if (wave_send(t, (ask.level << PLACE_BITS) + u, v) == NONE) return;
    device half* r = x + u * ask.x_row;
    for (uint i = 0; i < NET_IN; i++) r[i] = 0.0h;
    c.sums = false;
    Out o = inputs_at(idx + v * CAPIN, val + v * CAPIN, false);
    uint n = (uint)encode(c, t.leaf_pos[v >> 1], (int)(v & 1), o);
    for (uint k = 0; k < n; k++) r[idx[v * CAPIN + k]] = (half)val[v * CAPIN + k];
}
// its answers: `level`: which of the places to be emptied; slot 28 has its memory
kernel void w_late(SEA, device const half* y [[buffer(28)]], uint u [[thread_position_in_grid]]) {
    WAVE;
    WAway w;
    uint at;
    if (!late_at(t, (ask.level << PLACE_BITS) + u, w, at)) return;
    row_wide(rows + (size_t)(w.row & (cfg.ring - 1)) * OUT, y + u * ask.y_row);
    wave_late(t, w);
}
kernel void w_mend(SEA, uint i [[thread_position_in_grid]]) {
    WAVE;
    wave_mend(t, i);
}
kernel void w_back(SEA, device const float* out [[buffer(29)]], uint i [[thread_position_in_grid]]) {
    WAVE;
    wave_back(t, out, i);
}
// next to nothing: see `gm_beat`
kernel void w_beat(device uint* out [[buffer(0)]], uint i [[thread_position_in_grid]]) { out[i] = i; }

