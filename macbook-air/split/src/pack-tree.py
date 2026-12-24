import re
p='live/field-marshal/crates/engine/src/pvsearch.rs'; s=open(p).read()
def r(a,b,n=1):
    global s
    assert s.count(a)==n,(s.count(a),a); s=s.replace(a,b)
# ---- the table of positions
r("type Index = HashMap<u64, u32, BuildHasherDefault<KeyHasher>>;\n","""/// Which position a pair of turns leads to from another. Four bytes a place: eight bits of the
/// key's hash and the position's number, at least half the places empty. The key itself stands in the
/// position (`Node::from`), which a line that finds it reads next anyway: so a look costs one trip to
/// memory, where a table with the keys in it took two.
#[derive(Default)]
struct Index {
    at: Vec<u32>,
    n: usize,
}

/// Most positions a tree can hold (24 bits of a place name one).
const MOST_NODES: usize = (1 << 24) - 2;

impl Index {
    #[inline(always)]
    fn hash(key: u64) -> u64 {
        let x = key.wrapping_mul(0x9E37_79B9_7F4A_7C15);
        x ^ (x >> 32)
    }
    #[inline]
    fn get(&self, key: u64, nodes: &[Node]) -> Option<u32> {
        if self.n == 0 {
            return None;
        }
        let h = Self::hash(key);
        let (mask, tag) = (self.at.len() - 1, (h >> 56) as u32);
        let mut i = h as usize & mask;
        loop {
            let e = self.at[i];
            if e == 0 {
                return None;
            }
            if e >> 24 == tag {
                let id = (e & 0xff_ffff) - 1;
                if nodes[id as usize].from == key {
                    return Some(id);
                }
            }
            i = (i + 1) & mask;
        }
    }
    fn place(&mut self, key: u64, id: u32) {
        let h = Self::hash(key);
        let mask = self.at.len() - 1;
        let mut i = h as usize & mask;
        while self.at[i] != 0 {
            i = (i + 1) & mask;
        }
        self.at[i] = ((h >> 56) as u32) << 24 | (id + 1);
    }
    /// `key` leads to `id`; `nodes` are the positions put in before it (their keys in them).
    fn insert(&mut self, key: u64, id: u32, nodes: &[Node]) {
        if 2 * (self.n + 1) > self.at.len() {
            let old = std::mem::take(&mut self.at);
            self.at = vec![0; (2 * old.len()).max(1024)];
            for e in old {
                if e != 0 {
                    let id = (e & 0xff_ffff) - 1;
                    self.place(nodes[id as usize].from, id);
                }
            }
        }
        self.place(key, id);
        self.n += 1;
    }
    /// Empty, with room for `n` positions.
    fn empty(&mut self, n: usize) {
        self.n = 0;
        let want = (2 * n).next_power_of_two().max(1024);
        if self.at.len() < want {
            self.at = vec![0; want];
        } else {
            self.at.fill(0);
        }
    }
}

/// A position as the tree keeps it: the shots and blasts there are, not the places for more. A
/// `State` is 1.4 KB, nearly all of it such empty places.
#[derive(Clone)]
struct Kept(std::sync::Arc<[std::mem::MaybeUninit<u64>]>);

const SHOT: usize = std::mem::size_of::<Projectile>();
const BLAST: usize = std::mem::size_of::<Area>();
/// what stands before the shots in a `State`, in bytes
const PLAIN: usize = std::mem::offset_of!(State, projectiles);
const _: () = assert!(
    PLAIN % 8 == 0 && std::mem::align_of::<State>() == 8 && std::mem::offset_of!(State, areas) == PLAIN + MAX_PROJECTILES * SHOT
        && std::mem::size_of::<State>() == (PLAIN + MAX_PROJECTILES * SHOT + MAX_AREAS * BLAST).next_multiple_of(8)
);

impl Kept {
    fn new(s: &State) -> Kept {
        let (shots, blasts) = (s.n_projectiles as usize * SHOT, s.n_areas as usize * BLAST);
        let mut to = [std::mem::MaybeUninit::<u64>::uninit(); std::mem::size_of::<State>() / 8 + 1];
        // (a `State` is plain numbers, its parts in the order they are written down: `repr(C)`)
        unsafe {
            let (from, at) = (s as *const State as *const u8, to.as_mut_ptr() as *mut u8);
            std::ptr::copy_nonoverlapping(from, at, PLAIN + shots);
            std::ptr::copy_nonoverlapping(from.add(PLAIN + MAX_PROJECTILES * SHOT), at.add(PLAIN + shots), blasts);
        }
        Kept(std::sync::Arc::from(&to[..(PLAIN + shots + blasts).div_ceil(8)]))
    }
    fn state(&self) -> State {
        let mut s = std::mem::MaybeUninit::<State>::uninit();
        // (an empty place is all zeros: `EMPTY_PROJECTILE`, `EMPTY_AREA`)
        unsafe {
            let (from, at) = (self.0.as_ptr() as *const u8, s.as_mut_ptr() as *mut u8);
            std::ptr::copy_nonoverlapping(from, at, PLAIN);
            let plain = &*(at as *const Counts);
            let (shots, blasts) = (plain.n_projectiles as usize * SHOT, plain.n_areas as usize * BLAST);
            std::ptr::write_bytes(at.add(PLAIN), 0, std::mem::size_of::<State>() - PLAIN);
            std::ptr::copy_nonoverlapping(from.add(PLAIN), at.add(PLAIN), shots);
            std::ptr::copy_nonoverlapping(from.add(PLAIN + shots), at.add(PLAIN + MAX_PROJECTILES * SHOT), blasts);
            s.assume_init()
        }
    }
}
""")
r("""            let plain = &*(at as *const Counts);
            let (shots, blasts) = (plain.n_projectiles as usize * SHOT, plain.n_areas as usize * BLAST);
""","""            let count = |place: usize| *at.add(place) as usize;
            let (shots, blasts) = (count(std::mem::offset_of!(State, n_projectiles)) * SHOT, count(std::mem::offset_of!(State, n_areas)) * BLAST);
""")
# ---- the node
i=s.index("struct Node {\n"); j=s.index("\n}\n",i)
s=s[:i]+"""/// (its first half is all a line reads that only passes; the whole is one line of a big core's outer cache)
#[repr(C, align(128))]
struct Node {
    acts: [Vec<Act>; 2],
    n: u32,
    /// the results of those lines for fighter 0, added up (as `Act::w` over its turns)
    sum: f32,
    /// of those lines, the ones under way
    fly: u32,
    /// the network's value of this position for fighter 0
    v: f32,
    /// the position and the pair of turns that lead here, as in `Index`
    from: u64,
    /// the positions one pair of turns on, in the order they were found: the first, the last,
    /// and the next one after this among its own (`NONE`: there is none)
    first: u32,
    last: u32,
    next: u32,
    /// The position itself, kept from the first time a line is played on from here. A line
    /// then starts from the kept position nearest its end and plays only the turns after it,
    /// where it used to play every turn from the root again: on a line of four or five
    /// ticks all but the last were positions the search had already been through.
    state: Option<Kept>,
    /// While the turn lists are not made (`acts` empty): the network's second hidden layer for
    /// both views, from which `lists_at` makes them. A new position needs only its value;
    /// its lists are read the first time a line is played on from it, and about half the
    /// positions of a tree never see that line.
    rest: Option<Box<[f32]>>,
    /// with `PvConfig::known`: what the fighters know of each other here
    known: Option<Box<Known>>,"""+s[j:]
r("impl Node {\n    /// Both","""const NONE: u32 = u32::MAX;

impl Node {
    fn new(v: f32, acts: [Vec<Act>; 2], rest: Option<Box<[f32]>>, known: Option<Box<Known>>) -> Node {
        Node { acts, n: 0, sum: 0.0, fly: 0, v, from: u64::MAX, first: NONE, last: NONE, next: NONE, state: None, rest, known }
    }

    /// Both""")
r("""            let mut rest = vec![0.0f32""","""            let mut rest = vec![0.0f32""",0)
r("    Node { acts: [Vec::new(), Vec::new()], n: 0, sum: 0.0, fly: 0, v: ((g[0] - g[1]) * 0.5).tanh(), kids: Vec::new(), state: None, rest: Some(rest), known: known.map(Box::new) }","    Node::new(((g[0] - g[1]) * 0.5).tanh(), Default::default(), Some(rest), known.map(Box::new))")
r("""        let mut rest = [0.0f32; 2 * CLASSES];
        let mut seen""","""        let mut seen""")
r("""                self.r.out(k, 2 * i + f, &mut o[f]);
                rest[f * CLASSES..(f + 1) * CLASSES].copy_from_slice(&o[f][1..]);
            }""","""                self.r.out(k, 2 * i + f, &mut o[f]);
            }
            let rest = [&o[0][1..], &o[1][1..]].concat().into_boxed_slice();""")
r("                None => Node { acts: [Vec::new(), Vec::new()], n: 0, sum: 0.0, fly: 0, v, kids: Vec::new(), state: None, rest: Some(Box::new(rest)), known: None },","                None => Node::new(v, Default::default(), Some(rest), None),")
r("                Some(s) => Node { acts: lists_at(e, net, None, s, even, aim, &rest, pass, buf), n: 0, sum: 0.0, fly: 0, v, kids: Vec::new(), state: None, rest: None, known: None },","                Some(s) => Node::new(v, lists_at(e, net, None, s, even, aim, &rest, pass, buf), None, None),")
# ---- adding a position
r("""                let id = self.nodes.len() as u32;
                self.index.insert(key, id);
                self.nodes[(key >> 32) as usize].kids.push(((key & 0xffff_ffff) as u32, id));
                self.nodes.push(child);
                at = Some(id);""","""                at = Some(self.join(key, child));""")
r("""                            let (n, i0, i1) = *self.path.last().unwrap();
                            let id = self.nodes.len() as u32;
                            self.index.insert(key, id);
                            self.nodes[n as usize].kids.push(((i0 as u32) << 16 | i1 as u32, id));
                            self.nodes.push(child);""","""                            self.join(key, child);""")
r("""    fn select(&self, node: usize, x: usize) -> usize {""","""    /// A new position joins the tree under `key`. Returns its number.
    fn join(&mut self, key: u64, mut child: Node) -> u32 {
        let id = self.nodes.len() as u32;
        child.from = key;
        self.index.insert(key, id, &self.nodes);
        self.nodes.push(child);
        let above = &mut self.nodes[(key >> 32) as usize];
        let before = std::mem::replace(&mut above.last, id);
        if before == NONE { above.first = id; } else { self.nodes[before as usize].next = id; }
        id
    }

    /// The positions one pair of turns on from `node`: each pair (`Index`'s low half) and position.
    fn kids<'n>(&'n self, node: &'n Node) -> impl Iterator<Item = (u32, u32)> + 'n {
        let mut at = node.first;
        std::iter::from_fn(move || {
            let id = at;
            let c = self.nodes.get(id as usize)?;
            at = c.next;
            Some((c.from as u32, id))
        })
    }

    fn select(&self, node: usize, x: usize) -> usize {""")
r("            for &(pair, child) in &nd.kids {","            for (pair, child) in self.kids(nd) {",3)
r("            let child = self.index.get(&key).copied();","            let child = self.index.get(key, &self.nodes);")
r("            match self.index.get(&key) {\n                Some(&child) => {","            match self.index.get(key, &self.nodes) {\n                Some(child) => {")
r("        match self.index.get(&((i0 as u64) << 16 | i1 as u64)) {\n            Some(&child) => {","        match self.index.get((i0 as u64) << 16 | i1 as u64, &self.nodes) {\n            Some(child) => {")
r("            self.index.get(&((i0 as u64) << 16 | i1 as u64)).copied()","            self.index.get((i0 as u64) << 16 | i1 as u64, &self.nodes)")
r("""        self.nodes = Vec::new();""","""        self.nodes = Vec::new();""",0)
# ---- cutting the tree
i=s.index("        let mut old = std::mem::take(&mut self.nodes);\n        self.index.clear();"); j=s.index("        let_go(slots, order.len());",i)
s=s[:i]+"""        let mut old = std::mem::take(&mut self.nodes);
        self.index.empty(old.len());
        // copy the kept part in the order found: each position's children follow it
        let mut order: Vec<u32> = vec![start];
        let mut at = 0;
        while at < order.len() {
            let id = order[at] as usize;
            let mut kid = std::mem::replace(&mut old[id].first, NONE);
            old[id].last = NONE;
            let mut before: Option<usize> = None;
            while kid != NONE {
                let c = kid as usize;
                kid = std::mem::replace(&mut old[c].next, NONE);
                if old[c].n < least {
                    continue;
                }
                let new_id = order.len() as u32;
                order.push(c as u32);
                old[c].from = (at as u64) << 32 | (old[c].from & 0xffff_ffff);
                self.index.place(old[c].from, new_id);
                match before {
                    Some(b) => old[b].next = new_id,
                    None => old[id].first = new_id,
                }
                old[id].last = new_id;
                before = Some(c);
            }
            at += 1;
        }
        self.index.n = order.len() - 1;
        (old[start as usize].from, old[start as usize].next) = (u64::MAX, NONE);
        // (as much room as the tree had: it is likely to grow that far again)
        self.nodes = Vec::with_capacity(old.len().max(order.len()));
        let mut slots: Vec<Option<Node>> = old.into_iter().map(Some).collect();
        self.nodes.extend(order.iter().filter_map(|id| slots[*id as usize].take()));
"""+s[j:]
# ---- kept positions
s=s.replace("state: Option<std::sync::Arc<State>>","state: Option<Kept>").replace("between: Option<std::sync::Arc<State>>","between: Option<Kept>").replace("base: Option<std::sync::Arc<State>>","base: Option<Kept>")
r("let mut s = match &job.base { Some(state) => **state, None => *root };","let mut s = match &job.base { Some(kept) => kept.state(), None => *root };")
r("""        Some(state) => **state,
        None => *root,""","""        Some(kept) => kept.state(),
        None => *root,""")
s=s.replace("between = Some(std::sync::Arc::new(s));","between = Some(Kept::new(&s));")
s=s.replace("Some(n) => **self.nodes[n].state.as_ref().unwrap(),","Some(n) => self.nodes[n].state.as_ref().unwrap().state(),")
s=s.replace("nd.state = Some(std::sync::Arc::new(s));","nd.state = Some(Kept::new(&s));").replace("self.nodes[node].state = Some(std::sync::Arc::new(s));","self.nodes[node].state = Some(Kept::new(&s));")
i=s.index("    fn state_at(&self"); j=s.index("\n    }\n",i)
s=s[:i]+"""    fn state_at(&self, root: &State, path: &[(u32, u16, u16)]) -> State {
        let kept = (1..path.len()).rev().find_map(|k| self.nodes[path[k].0 as usize].state.as_ref().map(|s| (s.state(), k)));
        let (mut s, k) = kept.unwrap_or((*root, 0));
        for &(n, i0, i1) in &path[k..] {
            let nd = &self.nodes[n as usize];
            self.e.step(&mut s, &[nd.acts[0][i0 as usize].turn(), nd.acts[1][i1 as usize].turn()]);
        }
        s"""+s[j:]
r("""                    self.nodes[node].state = Some(s);
""","""                    self.nodes[node].state = Some(Kept::new(&s));
""")
r("""                                let state = self.state_at(root, &path[..path.len() - 1]);""","""                                let state = Kept::new(&self.state_at(root, &path[..path.len() - 1]));""")
open(p,'w').write(s)
q='live/field-marshal/crates/engine/src/state.rs'; t=open(q).read()
i=t.index("#[derive(Clone, Copy, Debug, PartialEq, Eq)]\npub struct State {"); j=t.index("\n}\n",i)
t=t[:i]+"""/// (In the order written: the search's tree keeps a position without its empty places, which
/// stand at the end, `pvsearch::Kept`.)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct State {
    pub tick: i32,
    pub fighters: [Fighter; 2],
    pub n_projectiles: u8,
    pub n_areas: u8,
    pub pads: [Pad; MAX_PADS],
    pub next_projectile_id: u32,
    pub zone_radius: i32,
    pub result: Option<MatchResult>,
    /// kept only so the state hash matches the official one; the engine never draws again
    pub seed: i64,
    pub rng: u64,
    pub projectiles: [Projectile; MAX_PROJECTILES],
    pub areas: [Area; MAX_AREAS],"""+t[j:]
open(q,'w').write(t)