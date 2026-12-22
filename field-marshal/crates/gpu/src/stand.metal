// ---------------------------------------------------------------- the tick of two who stand there
//
// In a solve hundreds of thousands of last ticks are asked for, but the two stand in few ways in
// them: what differs is the hp and the shots in the air, and neither changes where anybody ends.
// So every pair of bodies is played once for each way to stand (where the two are, what is ready,
// who has power, the pads near them), with nothing in the air and hp for everything, and kept
// (`ends`). A game lays its own hp, the shots in the air, frost that goes off and the zone over it
// (`lies`), which is all that is left to do: the turns of both and whom each one's shot hits
// depend on where the two stand alone and are kept with the lists (`GBody::any`, `mask_of`).
//
// One pair of bodies is a number for each side (ours first):
//   0-7 hp it loses to repulsors, collisions and walls; 8-9 packs it took before; 10 it has power;
//   11 it is pushed onto a pack, after it lost as much as 22-27 say, and only takes it if it has
//   hp left; 12-16, 17-21 where it ends, from where it stands (16 more); 28 it dashed: nothing hits it;
//   31 no room for what happens: the CPU plays it

struct GStand {
    ulong w;        // (the key with the other three mixed in, so that one half written is none)
    ulong a, b, c;  // ends + 1 | bodies << 32, 40 | our turns << 48; our list: bodies | turns << 24 | their turns << 48; theirs
};
struct GStandNew {
    ulong w;
    atomic_uint ends;
    uint n;
    ulong b, c;
};
// one that is made in this trip
struct GStandGame {
    uint game;      // the game it is made with
    uint ends;      // where its pairs go, and where they are on this trip's list
    uint pairs;
    uint any;       // its bodies on this trip's list
    uint nb[2], bodies[2];
};
static_assert(sizeof(GStand) == 32, "GStand");
static_assert(sizeof(GStandGame) == 32, "GStandGame");
constant uint E_POWER = 1u << 10, E_LATE = 1u << 11, E_DASH = 1u << 28, E_BAD = 1u << 31;
constant uint STAND = 1u << 31;  // (among those asked for: a stand, not a list)

inline uint mask_of(GTurn t) { return (uint)(ushort)t.ax | (uint)(ushort)t.ay << 16; }
inline int2 went_to(uint e) { return int2((int)((e >> 12) & 31) - 16, (int)((e >> 17) & 31) - 16); }
// a fighter's hp as the lead has it: with a rule that a kill is worth more, one who is dead costs that
inline int worth_of(int hp, int win) { return hp > 0 ? hp : -win; }

inline uint stand_pair(device const GStandGame& q, uint side, uint own, uint other) {
    return q.ends + (side == 0 ? own * q.nb[1] + other : other * q.nb[1] + own);
}
constant uint CAP_STANDS = 1024;                // made in a round, at the most (half of `CAP_NEED`)
constant uint STAND_MASK = (1u << 18) - 1;      // (`STAND_BITS`)
#ifndef WIN
#define WIN 0                                   // hp a kill is worth on top of what it takes
#endif

