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
    uint place;         // the line that waits for it + 1; NONE: known from the other half of a search only, without lists (`flow_known`)
    uint weave;         // lines that wait below it
    uint result;        // as `GPos::result`
    uint same;          // with N_SAME: the place of the same position, that this way leads to; else 1 when several ways lead here
                        // (in a search that two do together, `Flow::apart`: D_SHARED, D_OWN or 0)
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

// The tree of the search in waves (`wave.h`). The core's search reads it too, when it goes on from there (`flow_over`).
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
#define W_AWAY 4         /* its value is not there yet: its line is still out, or `spare` boards of it are with the Neural Engine */
#define W_LENT 5         /* the other half of the search does what comes after it (`joint.rs`): it counts like the end of a game with the value `v`, for `spare` lines so far */

struct WKid {
    uint from, id;      // the position | the round << NODE_BITS_; the child + 1
    uint at[2];         // where the child's lists are, 0: it has none, ENDED: the game is over there | the pair's turn << 24
};
#define ENDED 0xffffffu
