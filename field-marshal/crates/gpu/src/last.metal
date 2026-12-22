// ---------------------------------------------------------------- whole last ticks
//
// A game of one tick, for thousands of positions at once: what each side can guarantee itself
// when the other answers knowing its turn (the floor and the ceiling of `marshal::onetick`).
// A turn is a body (the move or dash, with the repulsor or nothing) and maybe a shot, and the
// shot changes nothing about where the two end up. So:
//   bodies: every body of one side against every body of the other, played by `step`;
//   shots:  which bodies of the other side each shot hits, against where those pairs ended;
//   bounds: each turn's worst answer, and the best of those a side.
// There is no limit on the shots a body may have. Up to 64 bodies a side (a bit each).

// (where `Trip` in chain.metal keeps the number of pairs to play)
constant uint N_HARD = 40;

struct GGame {
    uint world_x;   // which map and rules, and our seat in bit 8
    uint ends;      // where this game's pairs of bodies start (ours by row)
    uint any;       // where its bodies' masks start: ours, then theirs
    uint nb[2];     // bodies: ours, theirs
    uint bodies[2]; // where each side's bodies and turns are: a list many games share
    uint turns[2];
    uint first[2];  // the threads of its turns start here
    uint state;     // which of the states and flights
    uint nt1;       // how many turns are theirs
    uint pad[3];
};
struct GBody {
    uint code;     // the turn (`RawTurn::pack`)
    ushort bare;   // the same move without the repulsor
    ushort dash;
};
struct GTurn {
    ushort body;
    short shot;    // which attack, -1 none
    short ax, ay;  // the tile it is aimed at
};
struct GEnd {
    short hp[2];   // ours, theirs: after the tick, before this tick's shots
    char at[4];    // our tile, their tile
    uint powered;  // bit 0 our shot, bit 1 theirs
};
struct GBounds {
    atomic_int floor, ceiling;
    atomic_uint flags;
    uint pad;
};
static_assert(sizeof(GGame) == 64, "GGame");
static_assert(sizeof(GBody) == 8, "GBody");
static_assert(sizeof(GTurn) == 8, "GTurn");
static_assert(sizeof(GEnd) == 12, "GEnd");
static_assert(sizeof(GBounds) == 16, "GBounds");

// What becomes of one side's move when the other is not in its way.
struct GAlone {
    short hp;
    char x, y;     // where it ends
    char sx, sy;   // where it starts, and how it goes: `n` tiles, by so much each
    char dx, dy;
    uchar n;
    uchar pads;    // the pads it takes on its way, a bit each
    uchar powered;
    uchar hard;    // what it does matters to the other, whoever is where: every pair is played
    uchar dash, burst, pad[2];
};
static_assert(sizeof(GAlone) == 16, "GAlone");

inline void load_game(thread Ctx& c, constant GRules* worlds, device const uchar* walls, device const uchar* blocked, device const uchar* los, device const GSweep* sweeps, device const GWay* ways, device const GState& in, uint world, uint state) {
    c.R = &worlds[world];
    c.walls = walls;
    c.blocked = blocked;
    c.los = los;
    c.sweeps = sweeps;
    c.ways = ways + (ulong)state * GP;
    c.s.seed = in.seed;
    c.s.rng = in.rng;
    c.s.tick = in.tick;
    c.s.n_proj = 0;
    c.s.n_areas = in.n_areas;
    c.s.next_id = in.next_id;
    c.s.zone_radius = in.zone_radius;
    c.s.res_set = in.res_set;
    c.s.f[0] = in.f[0];
    c.s.f[1] = in.f[1];
    int na_in = min(max(in.n_areas, 0), GA);
    c.n_in = 0;
    c.n_ways = min(max(in.n_proj, 0), GP);
    c.air = 0;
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
}

// Each body as if the other was not there.
kernel void last_alone(constant GRules* worlds [[buffer(0)]],
                       device const uchar* walls [[buffer(1)]],
                       device const uchar* blocked [[buffer(2)]],
                       device const uchar* los [[buffer(3)]],
                       device const GState* states [[buffer(4)]],
                       device const GSweep* sweeps [[buffer(5)]],
                       device const GWay* flights [[buffer(6)]],
                       device const GGame* games [[buffer(7)]],
                       device const GBody* bodies [[buffer(8)]],
                       device const uint* body_game [[buffer(12)]],
                       device GAlone* alone [[buffer(13)]],
                       uint gid [[thread_position_in_grid]]) {
    uint g = body_game[gid];
    if (g == 0xFFFFFFFF) return;
    uint z = g >> 31;
    device const GGame& q = games[g & 0x7FFFFFFF];
    uint x = (q.world_x >> 8) & 1, i = z == 0 ? x : 1 - x;
    device const GBody& b = bodies[q.bodies[z] + gid - q.any - (z == 0 ? 0 : q.nb[0])];
    device const GState& in = states[q.state];
    CTX(c)
    load_game(c, worlds, walls, blocked, los, sweeps, flights, in, q.world_x & 127, q.state);
    // (the repulsor moves only the other)
    uint t[2];
    t[i] = b.code & 255;
    t[1 - i] = 0;
    Turn t0 = decode(c, t[0]);
    Turn t1 = decode(c, t[1]);
    c.s.f[1 - i].px = -100;
    c.s.f[1 - i].py = -100;
    if (c.flags == 0) step(c, t0, t1, 0);
    GAlone o;
    thread const GFighter& f = c.s.f[i];
    o.hp = (short)f.hp;
    o.x = (char)f.px;
    o.y = (char)f.py;
    o.powered = in.f[i].power_until != NO_BUFF || f.power_until != NO_BUFF;
    o.dash = (uchar)b.dash;
    o.burst = b.code > 255;
    bool hard = c.flags != 0;
    for (int k = 0; k < 2; k++) hard = hard || in.f[k].alive == 0 || in.f[k].hp <= 0 || in.f[k].invulnerable != 0;
    // (a buff it takes is the other's business only if a shot of its own is in the air)
    bool flies = false;
    for (int j = 0; j < c.n_ways; j++) flies = flies || c.ways[j].owner == (int)i;
    o.pads = 0;
    for (int k = 0; k < NPADS; k++) {
        if (c.s.pad_avail[k] == in.pad_avail[k]) continue;
        o.pads |= (uchar)(1u << k);
        hard = hard || (c.R->pad_kind[k] != 0 && flies) || in.pad_avail[k] == 0;
    }
    int px = in.f[i].px, py = in.f[i].py, dx = f.px - px, dy = f.py - py, n = imax_(iabs_(dx), iabs_(dy));
    o.hard = hard || !(dx == 0 || iabs_(dx) == n) || !(dy == 0 || iabs_(dy) == n);
    o.sx = (char)px;
    o.sy = (char)py;
    o.dx = (char)(dx > 0 ? 1 : dx < 0 ? -1 : 0);
    o.dy = (char)(dy > 0 ? 1 : dy < 0 ? -1 : 0);
    o.n = (uchar)n;
    alone[gid] = o;
}

// Is one of them in the other's way? Two dashes go tile by tile at the same time, and so do two
// steps; a dash comes before a step, and somebody who stays is there all the while.
inline bool meet(GAlone a, GAlone b) {
    if (a.dash != b.dash) {
        GAlone d = a.dash ? a : b, s = a.dash ? b : a;
        bool m = s.n != 0 && s.x == d.x && s.y == d.y;
        for (int k = 1; k <= d.n; k++) m = m || (d.sx + k * d.dx == s.sx && d.sy + k * d.dy == s.sy);
        return m;
    }
    int n = max(a.n, b.n);
    int2 p = int2(a.sx, a.sy), q = int2(b.sx, b.sy);
    bool m = false;
    for (int k = 1; k <= n; k++) {
        int2 to = k <= a.n ? p + int2(a.dx, a.dy) : p, go = k <= b.n ? q + int2(b.dx, b.dy) : q;
        m = m || all(to == go) || (all(to == q) && all(go == p));
        p = to;
        q = go;
    }
    return m;
}

// Every pair: put together from the two, or on the list of those to play.
kernel void last_pairs(device const GGame* games [[buffer(7)]],
                       device const uint* pair_game [[buffer(10)]],
                       device GEnd* ends [[buffer(11)]],
                       device const GAlone* alone [[buffer(13)]],
                       device uint* hard [[buffer(15)]],
                       device atomic_uint* n_hard [[buffer(26)]],
                       uint gid [[thread_position_in_grid]]) {
    uint g = pair_game[gid];
    if (g == 0xFFFFFFFF) return;
    device const GGame& q = games[g];
    uint at = gid - q.ends;
    GAlone a = alone[q.any + at / q.nb[1]], b = alone[q.any + q.nb[0] + at % q.nb[1]];
    bool touch = cheb(a.x, a.y, b.x, b.y) == 1 && ((a.burst && !b.dash) || (b.burst && !a.dash));
    if (a.hard || b.hard || touch || (a.pads & b.pads) != 0 || meet(a, b)) {
        hard[atomic_fetch_add_explicit(&n_hard[N_HARD], 1, memory_order_relaxed)] = gid;
        return;
    }
    GEnd o;
    o.hp[0] = a.hp;
    o.hp[1] = b.hp;
    o.at[0] = a.x;
    o.at[1] = a.y;
    o.at[2] = b.x;
    o.at[3] = b.y;
    o.powered = (uint)a.powered | (uint)b.powered << 1;
    ends[gid] = o;
}

kernel void last_bodies(constant GRules* worlds [[buffer(0)]],
                        device const uchar* walls [[buffer(1)]],
                        device const uchar* blocked [[buffer(2)]],
                        device const uchar* los [[buffer(3)]],
                        device const GState* states [[buffer(4)]],
                        device const GSweep* sweeps [[buffer(5)]],
                        device const GWay* flights [[buffer(6)]],
                        device const GGame* games [[buffer(7)]],
                        device const GBody* bodies [[buffer(8)]],
                        device const uint* pair_game [[buffer(10)]],
                        device GEnd* ends [[buffer(11)]],
                        device GBounds* bounds [[buffer(14)]],
                        device const uint* hard [[buffer(15)]],
                        device const uint* counts [[buffer(26)]],
                        uint tid [[thread_position_in_grid]]) {
    // (only those on the list, when there is one)
    uint gid = tid;
    if (counts[N_HARD + 7] != 0) {
        if (tid >= counts[N_HARD]) return;
        gid = hard[tid];
    }
    uint g = pair_game[gid];
    if (g == 0xFFFFFFFF) return;
    device const GGame& q = games[g];
    uint x = (q.world_x >> 8) & 1;
    uint at = gid - q.ends;
    uint a = at / q.nb[1], b = at % q.nb[1];
    uint t[2];
    t[x] = bodies[q.bodies[0] + a].code;
    t[1 - x] = bodies[q.bodies[1] + b].code;
    CTX(c)
    device const GState& in = states[q.state];
    load_game(c, worlds, walls, blocked, los, sweeps, flights, in, q.world_x & 127, q.state);
    bool had[2] = {in.f[0].power_until != NO_BUFF, in.f[1].power_until != NO_BUFF};
    Turn t0 = decode(c, t[0]);
    Turn t1 = decode(c, t[1]);
    if (c.flags == 0) step(c, t0, t1, 0);
    if (c.flags != 0) {
        atomic_fetch_or_explicit(&bounds[g].flags, c.flags, memory_order_relaxed);
        return;
    }
    GEnd o;
    o.powered = 0;
    for (uint z = 0; z < 2; z++) {
        uint i = z == 0 ? x : 1 - x;
        o.hp[z] = (short)c.s.f[i].hp;
        o.at[2 * z] = (char)c.s.f[i].px;
        o.at[2 * z + 1] = (char)c.s.f[i].py;
        // a buff that ran this tick shows before it or after it
        if (had[i] || c.s.f[i].power_until != NO_BUFF) o.powered |= 1u << z;
    }
    ends[gid] = o;
}

inline int shot_damage(constant GRules& R, int atk, bool powered) {
    int d = hit_damage(R.atk_damage[atk], R.armor);
    if (powered && R.pickups_on && R.has_power) return d * R.power_num / R.power_den;
    return d;
}

inline uint pair_at(device const GGame& q, uint side, uint own, uint other) {
    return q.ends + (side == 0 ? own * q.nb[1] + other : other * q.nb[1] + own);
}

kernel void last_shots(constant GRules* worlds [[buffer(0)]],
                       device const uchar* walls [[buffer(1)]],
                       device const GSweep* sweeps [[buffer(5)]],
                       device const GGame* games [[buffer(7)]],
                       device const GBody* bodies [[buffer(8)]],
                       device const GTurn* turns [[buffer(9)]],
                       device const GEnd* ends [[buffer(11)]],
                       device uint2* hits [[buffer(12)]],
                       device atomic_uint* any [[buffer(13)]],
                       device GBounds* bounds [[buffer(14)]],
                       device const uint* turn_game [[buffer(15)]],
                       uint gid [[thread_position_in_grid]]) {
    if (turn_game[gid] == 0xFFFFFFFF) return;
    // (whose turn it is in bit 31: 0 ours, 1 theirs)
    uint g = turn_game[gid] & 0x7FFFFFFF, z = turn_game[gid] >> 31;
    device const GGame& q = games[g];
    device const GTurn& t = turns[q.turns[z] + gid - q.first[z]];
    if (t.shot < 0) {
        hits[gid] = uint2(0);
        return;
    }
    constant GRules& R = worlds[q.world_x & 127];
    device const GBody* mine = bodies + q.bodies[z];
    device const GBody* other = bodies + q.bodies[1 - z];
    uint own = t.body, bare = mine[own].bare, n = q.nb[1 - z];
    int off = R.sweep_off[t.shot], reach = imax_(R.atk_speed[t.shot], 1) + 1;
    uint2 mask = uint2(0);
    for (uint o = 0; o < n; o++) {
        if (other[o].dash) continue;
        device const GEnd& end = ends[pair_at(q, z, own, o)];
        int mx = end.at[2 * z], my = end.at[2 * z + 1], ux = end.at[2 - 2 * z], uy = end.at[3 - 2 * z];
        if (cheb(mx, my, ux, uy) > reach) continue;
        // aimed from where the shooter's move ended, fired from where a push left it
        device const GEnd& moved = ends[pair_at(q, z, bare, other[o].bare)];
        int dx = (int)t.ax - (int)moved.at[2 * z], dy = (int)t.ay - (int)moved.at[2 * z + 1];
        if (dx == 0 && dy == 0) continue;
        if (off < 0 || iabs_(dx) > SWD || iabs_(dy) > SWD) {
            atomic_fetch_or_explicit(&bounds[g].flags, F_RAY, memory_order_relaxed);
            return;
        }
        device const GSweep& w = sweeps[off + (dy + SWD) * SWS + dx + SWD];
        if (w.n < 0) {
            atomic_fetch_or_explicit(&bounds[g].flags, F_RAY, memory_order_relaxed);
            return;
        }
        for (int k = 0; k < w.n; k++) {
            int px = mx + (int)w.tx[k], py = my + (int)w.ty[k];
            if (px < 0 || py < 0 || px >= R.w || py >= R.h || walls[R.walls_off + py * R.w + px] != 0) break;
            if (px == ux && py == uy) {
                mask[o >> 5] |= 1u << (o & 31);
                break;
            }
        }
    }
    hits[gid] = mask;
    uint at = 2 * (q.any + (z == 0 ? 0 : q.nb[0]) + own);
    if (mask.x) atomic_fetch_or_explicit(&any[at], mask.x, memory_order_relaxed);
    if (mask.y) atomic_fetch_or_explicit(&any[at + 1], mask.y, memory_order_relaxed);
}

kernel void last_bounds(constant GRules* worlds [[buffer(0)]],
                        device const GGame* games [[buffer(7)]],
                        device const GTurn* turns [[buffer(9)]],
                        device const GEnd* ends [[buffer(11)]],
                        device const uint2* hits [[buffer(12)]],
                        device const uint2* any [[buffer(13)]],
                        device GBounds* bounds [[buffer(14)]],
                        device uint* turn_game [[buffer(15)]],
                        uint gid [[thread_position_in_grid]]) {
    if (turn_game[gid] == 0xFFFFFFFF) return;
    uint g = turn_game[gid] & 0x7FFFFFFF, z = turn_game[gid] >> 31;
    // (from here on it holds what the turn is sure of; the smallest number: it is none)
    turn_game[gid] = 0x80000000;
    device const GGame& q = games[g];
    device const GTurn& t = turns[q.turns[z] + gid - q.first[z]];
    uint2 mask = hits[gid];
    // (a shot that hits nobody is the turn without it)
    if (t.shot >= 0 && mask.x == 0 && mask.y == 0) return;
    constant GRules& R = worlds[q.world_x & 127];
    int gun = R.gun;
    int hurt[2] = {0, 0};
    if (gun >= 0) {
        hurt[0] = shot_damage(R, gun, false);
        hurt[1] = shot_damage(R, gun, true);
    }
    uint own = t.body, n = q.nb[1 - z];
    device const uint2* back = any + q.any + (z == 0 ? q.nb[0] : 0);
    int worst = 0x7FFFFFFF;
    for (uint o = 0; o < n; o++) {
        device const GEnd& end = ends[pair_at(q, z, own, o)];
        int me = end.hp[z], you = end.hp[1 - z];
        if ((mask[o >> 5] >> (o & 31)) & 1) you = imax_(you - hurt[(end.powered >> z) & 1], 0);
        if ((back[o][own >> 5] >> (own & 31)) & 1) me = imax_(me - hurt[(end.powered >> (1 - z)) & 1], 0);
        worst = imin_(worst, counts(R, me) - counts(R, you));
    }
    turn_game[gid] = (uint)worst;
    if (z == 0) {
        atomic_fetch_max_explicit(&bounds[g].floor, worst, memory_order_relaxed);
    } else {
        atomic_fetch_min_explicit(&bounds[g].ceiling, -worst, memory_order_relaxed);
    }
}
