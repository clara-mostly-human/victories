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
#define REACHN 31      /* directions up to 31 tiles off a side have a number of their own: a turn aims 30 off at most, and its step may be stopped */
#define DIRW 64        /* (a power of two: both sides are read out of the number without a division) */
#define DIR_EXTRA (DIRW * DIRW)
#define TURNS_MAX 176  /* room for the turns of one list: at most 10 for staying, each step and each dash, and a few */
#define KINDS 68       /* kinds of turn the network has a number for */
#define NET_IN 663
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
    uchar who;                          // whose knowledge the position is (`State::since`): 0, 1, or 2 for nobody's
    uchar other, seen[GPADS], spare[2]; // for how many ticks it has not seen the other fighter and each pad, `AGES` at most
};
#define AGES 40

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
    int who = from.who, on = who & 1;
    bool in_sight = who < 2 && sees(c, f[on].px, f[on].py, f[1 - on].px, f[1 - on].py, c.R->sight);
    to.who = (uchar)who;
    to.other = (uchar)(who < 2 && !in_sight ? imin_((int)from.other + 1, AGES) : 0);
    EACH for (int p = 0; p < GPADS; p++) {
        bool seen = who >= 2 || p >= c.R->n_pads || sees(c, f[on].px, f[on].py, c.R->pad_x[p], c.R->pad_y[p], c.R->sight);
        to.seen[p] = (uchar)(seen ? 0 : imin_((int)from.seen[p] + 1, AGES));
    }
    to.spare[0] = to.spare[1] = 0;
    // (what did not fit for the first time here, from bit 8 on; `to.flags` has all of it since the root)
    return (uint)result | (flags & ~(uint)from.flags) << 8;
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
    if (s.who < 2) {
        // (a stocked pad's age is all the network reads)
        name_more(k, (uint)s.who | (uint)s.other << 8);
        uint x = 0;
        for (int i = 0; i < GPADS; i++) x |= (s.avail >> i & 1) != 0 ? (uint)s.seen[i] << (8 * i) : 0u;
        name_more(k, x);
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
#define B_SINCE_ (B_SOON_ + 2 * GPADS)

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
    int tick = s.tick, zone = s.zone, n_shot = s.n_shot, n_area = s.n_area, who = s.who;
    uint avail = s.avail;
    int respawn[GPADS], ages[1 + GPADS];
    ages[0] = s.other;
    EACH for (int p = 0; p < GPADS; p++) ages[1 + p] = s.seen[p];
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
        // (row and place in it are counted, not divided out: the M4 and M5 compile whole-number / and % by a constant like 7 wrong)
        for (int k = 0, r = 0, l = 0; k < 49; k++, l++) {
            if (l == 7) { l = 0; r++; }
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
    if (who < 2) {
        int b = B_SINCE_;                   // (either view has them in the first block, `pvnet::encode`)
        put(o, b, (float)imin_(ages[0], 10) / 10.0f);
        put(o, b + 1, (float)imin_(ages[0], 40) / 40.0f);
        EACH for (int i = 0; i < GPADS; i++) {
            if (i >= c.R->n_pads || ((avail >> i) & 1) == 0) continue;
            put(o, b + 2 + 2 * i, (float)imin_(ages[1 + i], 10) / 10.0f);
            put(o, b + 3 + 2 * i, (float)imin_(ages[1 + i], 40) / 40.0f);
        }
    }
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
    int more = aim.corner[x], corner = more & 3;
    bool reach = (more & 4) != 0, whole = (more & 8) != 0;  // (pvnet.rs `REACH`, `WHOLE`)
    int gap = cheb(f.px, f.py, o.px, o.py);
    // where it would shoot from (a step off the board is blocked: then this is not used). A dash: where it ends, at the first wall or
    // beside the other, when the list asks for that
    int to = steps ? m - 1 : (dash ? m - 9 : 0), run = steps ? 1 : 0;
    if (dash && (reach || whole)) {
        run = imin_((int)((c.free[f.py * w + f.px] >> (4 * to)) & 15), c.R->dash_dist);
        if (gap > 0 && o.px - f.px == gap * dxs(to) && o.py - f.py == gap * dys(to)) run = imin_(run, gap - 1);
    }
    int fx = iclamp_(f.px + run * dxs(to), 0, w - 1), fy = iclamp_(f.py + run * dys(to), 0, h - 1);
    bool sight = sees(c, f.px, f.py, o.px, o.py, c.R->sight);
    bool blocked = step_blocked(c, f.px, f.py, dir);
    int way = 2 * ((fy * w + fx) * w * h + o.py * w + o.px);
    int ax = c.reach[way], ay = c.reach[way + 1], bx = c.bounce[way], by = c.bounce[way + 1];

    bool idle = f.st == ST_IDLE;
    uint mv = !idle || m == 0 ? 0u : (dash ? (uint)(m - 7) << 4 : (uint)(m + 1));
    out[0] = mv;
    if (!idle) return m == 0 ? 1 : 0;
    if (dash && f.cd_dash != 0) return 0;
    bool onto = steps && fx == o.px && fy == o.py;  // the step onto the other's tile
    if (steps && (f.cd_move != 0 || blocked || (onto && !whole))) return 0;
    uint cds = cooldowns(f), have = 1;
    out[5] = mv | code_burst(ring);
    if (ring >= 0 && cooldown(cds, ring) == 0 && (gap <= 3 || (dash && gap <= 3 + c.R->dash_dist))) have |= BY_RING;
    if (onto) return have;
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
        // (`reach`: the engine's own rule, from the tile the turn ends on)
        bool tile = in_bounds(c, tx[k], ty[k]) && c.walls[ty[k] * w + tx[k]] == 0;
        bool falls = reach ? tile && !(tx[k] == fx && ty[k] == fy) && sees(c, fx, fy, tx[k], ty[k], imin_(c.R->arange[ice], c.R->sight)) : cheb(f.px, f.py, tx[k], ty[k]) <= c.R->arange[ice];
        if (throws && falls) have |= 64u << k;
    }
    // (a dash has these only where it brings the other into view)
    bool from_here = !dash || (whole && sees(c, fx, fy, o.px, o.py, c.R->sight));
    if (shoots && corner > 0 && from_here && !sight && cheb(fx, fy, o.px, o.py) <= c.R->sight && !(fx == o.px && fy == o.py)) {
        // the shot that reaches the other past a corner (at its own tile when it points there), or off a wall
        uint a = 0;
        if (ax != 0 || ay != 0) a = ax * (o.py - fy) == ay * (o.px - fx) ? code_attack(gun, o.px, o.py) : code_attack(gun, fx + ax, fy + ay);
        else if (corner > 1 && c.R->abounce[gun] > 0 && c.R->aspeed[gun] == 2 && (bx != 0 || by != 0)) a = code_attack(gun, fx + bx, fy + by);
        out[4] = mv | a;
        bool had = a == 0;
        EACH for (int k = 0; k < 3; k++) had = had || (((aims >> k) & 1) != 0 && out[1 + k] == out[4]);
        if (!had) have |= 16;
    }
    if (throws && corner > 2 && from_here && !sight) {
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

// A shot (`a`, `b`: its words in a position) flies one tick with nobody in its way: the open tiles it crosses, and how many. `on`: it is still in the air.
inline int flies(thread const World& c, thread uint& a, thread uint& b, thread int* tx, thread int* ty, thread bool& on) {
    int px = (int)((a >> 16) & 255), py = (int)(a >> 24), leg = (int)((a >> 8) & 255);
    on = leg < c.R->kmax;
    if (!on) return 0;
    device const GSweep& w = c.sweeps[(int)(b >> 16) * c.R->kmax + leg];
    // (as in `step`: along the edge of the board a shot may be on the tile past it)
    int ix = imin_(px, c.R->w - 1), iy = imin_(py, c.R->h - 1), n = (int)((w.b >> 6) & 7);
    uint past = (uint)(8 * (py - iy) + px - ix), last = 27u;
    ulong walls = c.near7[iy * c.R->w + ix];
    for (int i = 0; i < n; i++) {
        uint tile = i < 5 ? (w.a >> (6 * i)) & 63 : w.b & 63, at = tile + past;
        if (((uint)(walls >> (at - (at >> 3))) & 1) == 0) {
            tx[i] = px + way_x(tile);
            ty[i] = py + way_y(tile);
            last = tile;
            continue;
        }
        uint turn = (w.b >> (15 + 2 * i)) & 3;
        on = (a & 6) != 0 && turn != 0;
        if (!on) return i;
        uint from = (uint)(px + way_x(last)) | (uint)(py + way_y(last)) << 8;
        a = ((a & 255) - 2) | from << 16;
        b = from | dir_flip(b >> 16, turn == 1, turn == 2) << 16;
        return i;
    }
    uint end = (w.b >> 9) & 63;
    a = (a & 255) | ((a & 0xff00) + 0x100) | (uint)(px + way_x(end)) << 16 | (uint)(py + way_y(end)) << 24;
    return n;
}
// `PvConfig::dodge` (pvsearch.rs `ways_out`). First the tiles round fighter `x` that the other's shots in its sight cross in the next `DEEP` ticks,
// the other standing: a bit a tick in `at`. False: none of them would hit it where it stands (then `at` is not filled in); `into`: none crosses a tile round it.
#define DEEP 9
#define ROUND 7  /* a dash after a dash, and one to spare */
#define ROUNDS ((2 * ROUND + 1) * (2 * ROUND + 1))
inline bool crossed(thread const World& c, device const GPos& s, thread const GF& f, int x, bool into, thread ushort* at) {
    int tx[SWT], ty[SWT];
    bool hit = false;
    if (f.st != ST_IDLE) return false;
    for (int pass = 0; pass < 2; pass++) {
        for (int i = 0; i < ROUNDS && pass > 0; i++) at[i] = 0;
        for (int j = 0; j < s.n_shot; j++) {
            uint a = word(s, W_SHOTS + 2 * j), b = word(s, W_SHOTS + 2 * j + 1);
            if ((int)(a & 1) == x || !sees(c, f.px, f.py, (int)((a >> 16) & 255), (int)(a >> 24), c.R->sight)) continue;
            bool on = true;
            for (int k = 0; k < DEEP && on; k++) {
                int n = flies(c, a, b, tx, ty, on);
                for (int i = 0; i < n; i++) {
                    int dx = tx[i] - f.px, dy = ty[i] - f.py;
                    if (pass == 0) hit = hit || (dx == 0 && dy == 0) || (into && iabs_(dx) <= ROUND && iabs_(dy) <= ROUND);
                    else if (iabs_(dx) <= ROUND && iabs_(dy) <= ROUND) at[(dy + ROUND) * (2 * ROUND + 1) + dx + ROUND] |= (ushort)(1 << k);
                }
            }
        }
        if (!hit) return false;
    }
    return true;
}
// (`At`: where the ticks of the tiles are, a pointer to `ushort` in one of Metal's memories.) Is a tile with these ticks missed from tick `a` to before tick `b`?
inline bool unhurt(uint ticks, int a, int b) { return (ticks & ((1u << imin_(b, DEEP)) - 1) & ~((1u << imin_(a, DEEP)) - 1)) == 0; }
template <class At> inline uint ticks_at(thread const GF& f, At at, int px, int py) { return at[(py - f.py + ROUND) * (2 * ROUND + 1) + px - f.px + ROUND]; }
// how far a way of moving goes from a tile: `most` tiles, to the first wall or to beside the other
inline int run_of(thread const World& c, thread const GF& o, int px, int py, int dir, int most) {
    int gap = cheb(px, py, o.px, o.py), run = imin_((int)((free_steps(c, px, py) >> (4 * dir)) & 15), most);
    if (o.st != ST_DEAD && gap > 0 && o.px - px == gap * dxs(dir) && o.py - py == gap * dys(dir)) run = imin_(run, gap - 1);
    return run;
}
// it stands on a tile from tick `k` on, its step ready at tick `m`, its dash at tick `n`: can it stay unhurt with one of them at most?
template <class At> inline bool safe_from(thread const World& c, thread const GF& f, thread const GF& o, At at, int px, int py, int k, int m, int n) {
    uint here = ticks_at(f, at, px, py);
    m = imax_(m, k);
    n = imax_(n, k);
    if (unhurt(here, k, DEEP)) return true;
    bool walks = unhurt(here, k, m), dashes = unhurt(here, k, n), out = false;
    for (int d = 0; d < 8 && (walks || dashes); d++) {
        int far = run_of(c, o, px, py, d, c.R->dash_dist);
        out = out || (walks && far > 0 && unhurt(ticks_at(f, at, px + dxs(d), py + dys(d)), m, DEEP));
        out = out || (dashes && unhurt(ticks_at(f, at, px + far * dxs(d), py + far * dys(d)), n + 1, DEEP));
    }
    return out;
}
// does way of moving `m` (as in `turns_of`) still get it past them all?
template <class At> inline bool gets_out(thread const World& c, thread const GF& f, thread const GF& o, At at, int m) {
    int walks = f.cd_move, dashes = f.cd_dash, dir = m == 0 ? 0 : (m - 1) & 7;
    int far = m == 0 ? 0 : run_of(c, o, f.px, f.py, dir, m > 8 ? c.R->dash_dist : 1), px = f.px + far * dxs(dir), py = f.py + far * dys(dir);
    // (no shot hits a fighter in the tick of its dash)
    if (m > 8 && dashes == 0) return safe_from(c, f, o, at, px, py, 1, imax_(walks, 1 + c.R->dash_rec), c.R->dash_cd);
    bool steps = m > 0 && m <= 8 && walks == 0 && far > 0;
    if (!steps) return unhurt(ticks_at(f, at, f.px, f.py), 0, 1) && safe_from(c, f, o, at, f.px, f.py, 1, walks, dashes);
    return unhurt(ticks_at(f, at, px, py), 0, 1) && safe_from(c, f, o, at, px, py, 1, c.R->move_cd, dashes);
}

// the network's shares of the turns `code[0..n]` (`even` of them spread evenly), and the turns put in order of their share,
// the largest first (turns with the same share stay in the engine's order). `out`: a bit for each way of moving that gets it past the shots it sees, if that is asked for
// and one would hit it (`ways_out`), or with bit 32 it could step into the line of one (`ways_past`), else 0
inline uint ways_out(thread const World& c, device const GPos& s, int x, constant GAims& aim) {
    ushort at[ROUNDS];
    GF f = s.f[x], o = s.f[1 - x];
    uint out = 0;
    if ((aim.corner[x] & 16) == 0 || !crossed(c, s, f, x, (aim.corner[x] & 32) != 0, at)) return 0;
    for (int m = 0; m < MOVES; m++) out |= gets_out(c, f, o, at, m) ? 1u << m : 0u;
    return (aim.corner[x] & 32) != 0 && out == (1u << MOVES) - 1 ? 0 : out;
}
inline void shares(device const float* logits, float even, uint out, int n, thread uint* code, thread float* prior) {
    float top = -1e30f;
    uchar same[KINDS];
    for (int k = 0; k < KINDS; k++) same[k] = 0;
    for (int i = 0; i < n; i++) same[kind_of_turn(code[i])]++;
    for (int i = 0; i < n; i++) {
        int k = kind_of_turn(code[i]);
        prior[i] = logits[k] - (same[k] > 1 ? log((float)same[k]) : 0.0f);
        if (prior[i] > top) top = prior[i];
    }
    float total = 0.0f, saved = 0.0f;
    for (int i = 0; i < n; i++) {
        prior[i] = exp(prior[i] - top);
        total += prior[i];
        if ((out >> (kind_of_turn(code[i]) / 4)) & 1) saved += prior[i];
    }
    if (out != 0 && saved > 1e-6f * total) {
        for (int i = 0; i < n; i++) {
            if (((out >> (kind_of_turn(code[i]) / 4)) & 1) == 0) prior[i] = 0.0f;
        }
        total = saved;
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
