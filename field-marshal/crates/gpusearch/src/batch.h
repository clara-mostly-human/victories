// A batch as the search asks for it and gets it back, for the processor and the graphics chip.
//
// The chip writes positions, lists of turns and one answer a position (`GGot`). Lists start at 128 bytes, so that the core never writes in a line of memory
// that the chip is still writing.

#ifdef __METAL_VERSION__
inline uint aadd(device uint* p, uint v) { return atomic_fetch_add_explicit((device atomic_uint*)p, v, memory_order_relaxed); }
inline uint aswap(device uint* p, uint v) { return atomic_exchange_explicit((device atomic_uint*)p, v, memory_order_relaxed); }
#endif

#define NONE 0xffffffffu

// a turn of a list: its share, and in a tree the lines that took it and their results from its fighter's side
struct GAct {
    uint code;
    float prior;
    uint n;
    float w;
};
inline void new_act(device GAct& a, uint code, float prior) {
    a.code = code;
    a.prior = prior;
    a.n = 0;
    a.w = 0.0f;
}
// what the lists of turns are made with
struct GCfg {
    float even;     // the part of the shares that all turns get alike
    uint max_acts;  // turns there is room for
};

#define FIRST_TURNS 4
#define NO_TURN -65504.0f   /* the share where a list has ended: the least number half a float can say */
struct GAsk {
    uint id, from;    // the position to work out, and the one before it (NONE: `id` is in place, only its answer is wanted)
    uint code[2];     // the turns between them
};
struct GGot {
    float v;
    uint result;      // as `GPos::result`; 256 when it did not fit
    uint acts[2], len[2];
    ushort first[2][FIRST_TURNS];  // the shares of each list's first turns as half floats, NO_TURN behind the last: all that `lines.h` needs of most lists
};
#define LIST_STEP 8   /* turns a list's room is a multiple of */
// Batches may be worked on side by side, so each of those out at once has a part of the store of lists to itself.
#define PARTS 4
#define PART_LEN(max_acts) ((max_acts) / PARTS / LIST_STEP * LIST_STEP)
#define LIST0 (LIST_STEP + 2 * 256)   /* where all the other lists begin: a root's own come before them, with room for shots ahead of a moving target */
