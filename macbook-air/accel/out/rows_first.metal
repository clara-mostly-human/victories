// ---------------------------------------------------------------- rows and columns of last ticks
//
// Many last ticks at once, each asked for one row (what a turn of ours comes to against each of theirs), one
// column, or its whole table. `rows_ready` lays a game's hp, the shots in the air, frost and the zone over its
// stand once (`GReady`); a cell is then two looks at the kept pair of bodies and at whom the two shots hit.
// A lane does one ask alone, so nothing waits for anything else.
//
// A cell is what the tick changes in our lead (`GMiss::here` taken off), with a kill counted as `GRules::kill` says.

constant int RSHOTS = 4;            // in the air over one game: with more it goes back
constant short CELL_BAD = -32768;   // no answer from the GPU for this one
struct GOver {                      // a shot in the air, or frost that goes off
    ushort d, p;                    // what it takes, and with power
    uint on[8];                     // the tiles it is on, of 15 by 15 around where its target stands
};
struct GReady {
    uint ends, why;                 // its pairs of bodies; not 0: not from here
    uint turns[2];
    ushort nt[2];
    uchar nb1, nover, over0, radius; // their bodies; shots over it, the first `over0` of them over us
    short here, win;
    uchar hp[2], hurt[2];
    ushort zone[2];
    char from[4];
    uchar pack, most, pad[2];
    GOver over[RSHOTS];
};
static_assert(sizeof(GReady) == 48 + 36 * RSHOTS, "GReady");
struct GAsk {
    uint game, line, at;            // line: whose (the top bit: theirs), and which turn; at: where its cells go
};

kernel void rows_ready(constant GRules* worlds [[buffer(0)]],
                       device const uchar* walls [[buffer(1)]],
                       device const uchar* los [[buffer(3)]],
                       device const GState* states [[buffer(4)]],
                       device const GWay* ways_all [[buffer(6)]],
                       device const GStand* stands [[buffer(11)]],
                       device GReady* ready [[buffer(12)]],
                       constant uint& games [[buffer(13)]],
                       device const GNode* nodes [[buffer(16)]],
                       device const ulong* keys [[buffer(17)]],
                       device const GLine* lines [[buffer(18)]],
                       device const uint* cell_line [[buffer(19)]],
                       device const uint* game_miss [[buffer(22)]],
                       device const GMiss* misses [[buffer(27)]],
                       uint id [[thread_position_in_grid]]) {
    uint gid = id % games, m = game_miss[gid];
    device GReady& o = ready[id];
    GStand p;
    o.why = F_NO_ROOM;
    if (!stand_find(stands, STAND_MASK, keys[gid], p)) return;
    uint world_x = nodes[lines[cell_line[misses[m].cell]].node].world_x, x = (world_x >> 8) & 1;
    constant GRules& R = worlds[world_x & 127];
    device const GState& s = states[m];
    device const GWay* ways = ways_all + (ulong)m * GP;
    uint why = s.res_set != 0 || R.max_hp > 255 ? F_INPUT : 0;
    o.ends = (uint)p.a - 1;
    o.nb1 = (uchar)(p.a >> 40);
    o.nt[0] = (ushort)(p.a >> 48);
    o.nt[1] = (ushort)(p.b >> 48);
    if (o.nt[0] == 0 || o.nt[1] == 0) why |= F_MANY;
    o.turns[0] = (uint)(p.b >> 24) & 0xFFFFFF;
    o.turns[1] = (uint)(p.c >> 24) & 0xFFFFFF;
    o.radius = (uchar)clamp(s.zone_radius, 0, 255);
    o.here = (short)misses[m].here;
    o.win = (short)R.kill;
    o.pack = (uchar)R.health_amount;
    o.most = (uchar)R.max_hp;
    for (int k = 0; k < 2; k++) o.hurt[k] = R.gun >= 0 ? (uchar)shot_damage(R, R.gun, k == 1) : 0;
    for (uint z = 0; z < 2; z++) {
        device const GFighter& f = s.f[z == 0 ? x : 1 - x];
        o.hp[z] = (uchar)f.hp;
        o.from[2 * z] = (char)(f.px - R.cx);
        o.from[2 * z + 1] = (char)(f.py - R.cy);
        o.zone[z] = (ushort)(R.z_dbase + R.z_dstep * idiv_e(f.ticks_outside, R.z_dstep_ticks));
        if (f.alive == 0 || f.hp <= 0 || f.invulnerable != 0) why |= F_INPUT;
    }
    int nw = imin_(imax_(s.n_proj, 0), GP), na = imin_(imax_(s.n_areas, 0), GA), n = 0;
    for (uint z = 0; z < 2; z++) {
        device const GFighter& f = s.f[z == 0 ? x : 1 - x];
        for (int j = 0; j < nw; j++) {
            device const GWay& w = ways[j];
            if (w.n < 0) why |= F_RAY;
            if (w.n <= 0 || (w.owner == (int)x ? 1u : 0u) != z) continue;
            if (n == RSHOTS) { why |= F_MANY; break; }
            GOver v{};
            int d = hit_damage(w.damage, R.armor);
            v.d = (ushort)min(d, 255);
            v.p = (ushort)min(R.pickups_on && R.has_power ? d * R.power_num / R.power_den : d, 255);
            for (int i = 0; i < min((int)w.n, 14); i++) {
                int dx = w.on[2 * i] - f.px + AIR, dy = w.on[2 * i + 1] - f.py + AIR;
                if (dx < 0 || dy < 0 || dx >= AIRS || dy >= AIRS) continue;
                uint at = (uint)(dy * AIRS + dx);
                v.on[at >> 5] |= 1u << (at & 31);
            }
            o.over[n++] = v;
        }
        for (int j = 0; j < na; j++) {
            if (s.a[j].explodes != s.tick) continue;
            GArea b = s.a[j];
            if ((b.owner == (int)x ? 1u : 0u) != z) continue;
            if (n == RSHOTS) { why |= F_MANY; break; }
            if (b.radius > LOSR) { why |= F_SIGHT; break; }
            GOver v{};
            int d = hit_damage(b.damage, R.armor);
            v.d = (ushort)min(d, 255);
            v.p = (ushort)min(R.pickups_on && R.has_power ? d * R.power_num / R.power_den : d, 255);
            for (int py = max(max(b.py - b.radius, f.py - AIR), 0); py <= min(min(b.py + b.radius, f.py + AIR), R.h - 1); py++) {
                for (int px = max(max(b.px - b.radius, f.px - AIR), 0); px <= min(min(b.px + b.radius, f.px + AIR), R.w - 1); px++) {
                    if (walls[R.walls_off + py * R.w + px] != 0) continue;
                    if ((b.px != px || b.py != py) && los[R.los_off + (b.py * R.w + b.px) * LOSS * LOSS + (py - b.py + LOSR) * LOSS + (px - b.px + LOSR)] == 0) continue;
                    uint at = (uint)((py - f.py + AIR) * AIRS + px - f.px + AIR);
                    v.on[at >> 5] |= 1u << (at & 31);
                }
            }
            o.over[n++] = v;
        }
        if (z == 0) o.over0 = (uchar)n;
    }
    o.nover = (uchar)n;
    o.why = why;
}

// The hp of side `z` after the tick, but for this tick's shots.
inline int left_of(device const GReady& g, uint e, uint other, int z, thread bool& odd) {
    int h = g.hp[z], lost = (int)(e & 255), packs = (int)(e >> 8) & 3;
    if (packs != 0) h = min((int)g.most, h + packs * g.pack);
    odd = odd || (e & E_BAD) != 0;
    if ((e & E_LATE) != 0) {
        int before = (int)(e >> 22) & 63;
        h = h > before ? min((int)g.most, h - before + g.pack) : 0;
        lost -= before;
    }
    h -= lost;
    int2 to = went_to(e);
    if ((e & E_DASH) == 0) {
        uint at = (uint)((clamp(to.y, -AIR, AIR) + AIR) * AIRS + clamp(to.x, -AIR, AIR) + AIR);
        for (int j = z == 0 ? 0 : g.over0; j < (z == 0 ? g.over0 : g.nover); j++) {
            if (((g.over[j].on[at >> 5] >> (at & 31)) & 1) != 0) h -= (other & E_POWER) != 0 ? g.over[j].p : g.over[j].d;
        }
    }
    int2 at = abs(int2(g.from[2 * z], g.from[2 * z + 1]) + to);
    if (max(at.x, at.y) > g.radius) h -= g.zone[z];
    return max(h, 0);
}
inline short cell_of(device const GReady& g, uint2 e, GTurn t, GTurn u) {
    bool odd = false;
    int h0 = left_of(g, e.x, e.y, 0, odd), h1 = left_of(g, e.y, e.x, 1, odd);
    if (u.shot >= 0 && t.body < 32 && ((mask_of(u) >> t.body) & 1) != 0) h0 -= g.hurt[(e.y & E_POWER) != 0 ? 1 : 0];
    if (t.shot >= 0 && u.body < 32 && ((mask_of(t) >> u.body) & 1) != 0) h1 -= g.hurt[(e.x & E_POWER) != 0 ? 1 : 0];
    return odd ? CELL_BAD : (short)(worth_of(h0, g.win) - worth_of(h1, g.win) - g.here);
}

// One row or one column a lane.
kernel void rows_line(device const GTurn* turns [[buffer(9)]],
                      device const uint2* ends [[buffer(10)]],
                      device const GReady* ready [[buffer(12)]],
                      device const GAsk* asks [[buffer(14)]],
                      device short* cells [[buffer(5)]],
                      uint id [[thread_position_in_grid]]) {
    GAsk a = asks[id];
    device const GReady& g = ready[a.game];
    uint z = a.line >> 31, n = g.nt[1 - z];
    if (g.why != 0) {
        cells[a.at] = CELL_BAD;
        return;
    }
    GTurn own = turns[g.turns[z] + (a.line & 0x7FFFFFFF)];
    device const GTurn* theirs = turns + g.turns[1 - z];
    device const uint2* e = ends + g.ends + (z == 0 ? own.body * g.nb1 : own.body);
    uint by = z == 0 ? 1 : g.nb1;
    for (uint i = 0; i < n; i++) {
        GTurn u = theirs[i];
        uint2 k = e[u.body * by];
        cells[a.at + i] = z == 0 ? cell_of(g, k, own, u) : cell_of(g, k, u, own);
    }
}

// A whole table a lane, row after row. (`asks[].at`: where it goes.)
kernel void rows_table(device const GTurn* turns [[buffer(9)]],
                       device const uint2* ends [[buffer(10)]],
                       device const GReady* ready [[buffer(12)]],
                       device const GAsk* asks [[buffer(14)]],
                       device short* cells [[buffer(5)]],
                       uint id [[thread_position_in_grid]]) {
    GAsk a = asks[id];
    device const GReady& g = ready[a.game];
    if (g.why != 0) {
        cells[a.at] = CELL_BAD;
        return;
    }
    uint n = g.nt[1], all = g.nt[0] * n;
    device const GTurn* ours = turns + g.turns[0], * theirs = turns + g.turns[1];
    device const uint2* e = ends + g.ends;
    for (uint c = 0, i = 0, j = 0; c < all; c++) {
        GTurn t = ours[i], u = theirs[j];
        cells[a.at + c] = cell_of(g, e[t.body * g.nb1 + u.body], t, u);
        if (++j == n) { j = 0; i++; }
    }
}
