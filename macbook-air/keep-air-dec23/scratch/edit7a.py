import re
p='pass.metal'
t=open(p).read()
def r(a,b,n=1):
    global t
    assert t.count(a)==n,(a[:90],t.count(a)); t=t.replace(a,b)
r("// other would. A position in which we start a setup","""// other would. 6 (ANSWERS): both begin with their odds (as flat as `all_habits` was given them) and then answer each other `answer >> 8`
// times: a move is likelier by e^(so much a hp) for what it leaves the one who makes it against the odds the other had before.
// A position in which we start a setup""")
r("template <uint NA_MOST, uint NB_MOST, bool MIXING, bool HELD>\n[[kernel]] void pass(","template <uint NA_MOST, uint NB_MOST, bool MIXING, bool HELD, bool ANSWERS>\n[[kernel]] void pass(")
r("    const uint answer = which.pad[0], place","    const uint answer = which.pad[0] & 255, place")
r("float a[MIXING ? NA_MOST * NB_MOST : 1], b[MIXING ? NA_MOST * NB_MOST : 1]","float a[MIXING || ANSWERS ? NA_MOST * NB_MOST : 1], b[MIXING || ANSWERS ? NA_MOST * NB_MOST : 1]")
r("            const float x = on ? -1 - after.x : after.x;\n","""            const float x = on ? -1 - after.x : after.x;
            if (ANSWERS) {
                a[m * NB_MOST + j] = after.y;
                b[m * NB_MOST + j] = x;
                continue;
            }
""")
r("        get[m] = all > 0 ? sum / all : 0;\n","""        if (ANSWERS) {
            gas[m++] = ga;
            continue;
        }
        get[m] = all > 0 ? sum / all : 0;
""")
r("    if (answer == 5) v = both.xy / both.z;\n    uint go = gas[best];\n","""    if (answer == 5) v = both.xy / both.z;
    // (ANSWERS: how much more than on average the best move of each leaves it)
    float ours_more = 0, theirs_more = 0;
    if (ANSWERS) {
        const float slope = float(which.pad[1] >> 8) * 0x1p-32f;
        float ps[NA_MOST], qs[NB_MOST], us[NA_MOST], ts[NB_MOST];
        const uint rounds = which.pad[0] >> 8;
        uint worst = 0;
        for (uint round = 0; round <= rounds; round++) {
            // (the odds by what each move left against the odds of the round before)
            const float up = most, down = top;
            float all = 0;
            for (uint i = 0; i < m; i++) all += ps[i] = (CA == 0 ? 1.0f : own[gas[i]]) * (round == 0 ? 1.0f : exp(slope * (us[i] - up)));
            for (uint i = 0; i < m; i++) ps[i] /= all;
            all = 0;
            for (uint j = 0; j < n; j++) all += qs[j] = (CB == 0 ? 1.0f : p[gbs[j]]) * (round == 0 ? 1.0f : exp(slope * (ts[j] - down)));
            for (uint j = 0; j < n; j++) qs[j] /= all;
            for (uint j = 0; j < n; j++) ts[j] = 0;
            most = top = -INFINITY;
            v = 0;
            for (uint i = 0; i < m; i++) {
                float2 row = 0;
                for (uint j = 0; j < n; j++) {
                    const float2 is = float2(b[i * NB_MOST + j], a[i * NB_MOST + j]);
                    row += qs[j] * is;
                    ts[j] = fma(ps[i], is.y - is.x, ts[j]);
                }
                v += ps[i] * row;
                us[i] = row.x - row.y;
                if (us[i] > most) {
                    most = us[i];
                    best = i;
                }
            }
            for (uint j = 0; j < n; j++) {
                if (ts[j] > top) {
                    top = ts[j];
                    worst = j;
                }
            }
        }
        ours_more = most - (v.x - v.y);
        theirs_more = top - (v.y - v.x);
        answered = gbs[worst];
    }
    uint go = gas[best];
""")
r("""        ends = answer == 5 || paid.y - paid.x >= (answer >= 3 ? on.y - on.x : on.y);
    } else if (g > 0) {
        start = answer == 5 || paid.x - paid.y >= on.x - on.y;
    }""","""        ends = answer == 5 || paid.y - paid.x >= (answer >= 3 ? on.y - on.x + theirs_more * rest : on.y);
    } else if (g > 0) {
        start = answer == 5 || paid.x - paid.y >= on.x - on.y + ours_more * rest;
    }""")
r("    bool start = false, ends = false;\n","    // (`rest`: what is left of the best move's worth when a setup may be on only because a weapon waits)\n    const float rest = FADE * (1 - waiting.x - waiting.y);\n    bool start = false, ends = false;\n")
r("#define PASS(name, m, n, x, y) template [[host_name(name)]] [[kernel]] decltype(pass<m, n, x, y>) pass<m, n, x, y>","#define PASS(name, m, n, x, y) template [[host_name(name)]] [[kernel]] decltype(pass<m, n, x, y, false>) pass<m, n, x, y, false>\n#define ANSWER(name, m, n) template [[host_name(name)]] [[kernel]] decltype(pass<m, n, false, false, true>) pass<m, n, false, false, true>")
i=t.rindex("#endif")
t=t[:i]+"".join(f'ANSWER("pass_{a}_{b}_answers", {a}, {b});\n' for a in (1,9,17) for b in (1,9,17))+t[i:]
open(p,'w').write(t)

p='pass.rs'
t=open(p).read()
r("    Habit,\n}\n","""    Habit,
    /// both begin with their odds (as `all_habits` has them) and answer each other so many times: a move is likelier by
    /// e^(the first number) for every hp it leaves the one who makes it against the odds the other had before
    Answers(f32, u32),
}
impl Answer {
    /// Neither of the two picks one move.
    pub fn by_odds(&self) -> bool {
        matches!(self, Answer::Habit | Answer::Answers(..))
    }

    /// `Answers`: by how much the logarithm of a move's odds goes up for one of the tables' numbers, as the GPU counts it.
    pub fn slope(&self, hp: f32) -> f64 {
        match self { Answer::Answers(x, _) => bits(*x, hp) as f64 / (1u64 << 32) as f64, _ => 0.0 }
    }
}
fn bits(x: f32, hp: f32) -> u32 {
    let k = (x as f64 / hp as f64 * (1u64 << 32) as f64).round();
    assert!((0.0..(1 << 24) as f64).contains(&k), "{x} a hp");
    k as u32
}
""")
r("Answer::Habit => (5, 0.0) };","Answer::Habit => (5, 0.0), Answer::Answers(_, n) => (6 | n << 8, 0.0) };")
r("((share * 1024.0) as u32) << 8,","(if let Answer::Answers(x, _) = kept { bits(x, self.form.hp) } else { (share * 1024.0) as u32 }) << 8,")
r("        let (answer, share) = match answer {","        let kept = answer;\n        let (answer, share) = match answer {")
r("(x.pass[if held { 2 } else { mixing as usize }],","(x.pass[if held { 2 } else if matches!(answer, Answer::Answers(..)) { 3 } else { mixing as usize }],")
open(p,'w').write(t)
p='lib.rs'
t=open(p).read()
r("    pass: [u32; 3],","    pass: [u32; 4],")
r("the third with the moves held","the third with the moves held, the fourth\n    /// where both answer each other")
r('kernel(&format!("pass_{}_{}_held", few(ca), few(cb)), [ca, cb])?] } else { [NONE; 3] }','kernel(&(x.clone() + "_held"), [ca, cb])?, kernel(&(x + "_answers"), [ca, cb])?] } else { [NONE; 4] }')
open(p,'w').write(t)

p='bin/onepass.rs'
t=open(p).read()
r("""    /// as `MoveGpu::all_habits` has them
    sets: [Odds; 4],
}
""","""    /// as `MoveGpu::all_habits` has them
    sets: [Moves; 4],
}

/// `Odds`, each to the power of --flat X.
struct Moves {
    tiles: usize,
    p: Vec<f32>,
}
impl Moves {
    fn new(m: &MoveMap, odds: Odds) -> Moves {
        let args: Vec<String> = std::env::args().collect();
        let flat = args.iter().position(|a| a == "--flat").map_or(1.0, |i| args[i + 1].parse::<f32>().unwrap());
        let tiles = m.tiles.len();
        Moves { tiles, p: (0..tiles * 4 * GOS).flat_map(|i| { let v = odds.of(i / GOS / 4, i / GOS % 4, i % GOS); assert_eq!(v.len(), tiles); v.iter().map(|x| if flat == 1.0 { *x } else { x.powf(flat) }).collect::<Vec<f32>>() }).collect() }
    }
    fn of(&self, other: usize, can: usize, go: usize) -> &[f32] {
        &self.p[((other * 4 + can) * GOS + go) * self.tiles..][..self.tiles]
    }
}
""")
r("""    fn new(by: [[Odds; 2]; 2]) -> Habits {
        let [[a, b], [c, d]] = by;""","""    fn new(m: &MoveMap, by: [[Odds; 2]; 2]) -> Habits {
        let [[a, b], [c, d]] = by.map(|x| x.map(|x| Moves::new(m, x)));""")
t=t.replace("Habits::new([&weights","Habits::new(&m, [&weights")
r("""        "habit" => Answer::Habit,
        x if x.starts_with("seesfor")""","""        "habit" => Answer::Habit,
        // (answers:0.15:2: so much a hp, so many rounds; with --flat 0.6)
        x if x.starts_with("answers") => { let v: Vec<&str> = x.split(':').collect(); Answer::Answers(v[1].parse().unwrap(), v[2].parse().unwrap()) }
        x if x.starts_with("seesfor")""")
r("large[2] <= least && answer != Answer::Habit;","large[2] <= least && !answer.by_odds();")
r("(held || answer == Answer::Habit) &&","(held || answer.by_odds()) &&")
r("Answer::SeesFor(_) | Answer::Habit) = (word(\"--out\"), answer)","Answer::SeesFor(_) | Answer::Habit | Answer::Answers(..)) = (word(\"--out\"), answer)")
r("(power, word(\"--running\"), match answer { Answer::SeesFor(x) => Some(x), Answer::Habit => Some(0.0), _ => None })","(power, word(\"--running\"), match answer { Answer::SeesFor(x) => Some(x), Answer::Habit | Answer::Answers(..) => Some(0.0), _ => None })")
r("""Answer::Habit => (0.0, true), _ => panic!("no check for {answer:?}") };""","""Answer::Habit | Answer::Answers(..) => (0.0, true), _ => panic!("no check for {answer:?}") };
    let answers = match answer { Answer::Answers(_, n) => Some((answer.slope(PER_HP), n)), _ => None };""")
# the cores' check
r("""                    let each: Vec<[f64; 2]> = ours.iter().map(|(x, wa2)| {
                        let after: Vec<(f64, f64, f64)> = theirs""","""                    let mut more = [0.0; 2];
                    let mut answered = None;
                    if let Some((slope, rounds)) = answers {
                        let after: Vec<Vec<[f64; 2]>> = ours.iter().map(|(x, wa2)| theirs.iter().map(|(y, wb2)| {
                            let (a2, b2) = m.after(a, b, *x, *y);
                            let to = place(a2, b2, *wa2, *wb2);
                            let [g, l] = turn([a, b], [a2, b2], [*x, *y], to, false).unwrap_or(then[to]);
                            [get(g) as f64, l as f64]
                        }).collect()).collect();
                        let ps: Vec<f64> = ours.iter().map(|(x, _)| if cans[wa] == 0 { 1.0 } else { odds.us(cans[wb], i, cans[wa], *x)[from] as f64 }).collect();
                        let x = answering(&after, &ps, &chances, slope, rounds);
                        more = x.more;
                        answered = Some(x);
                    }
                    let each: Vec<[f64; 2]> = if let Some(x) = &answered { x.each.clone() } else { ours.iter().map(|(x, wa2)| {
                        let after: Vec<(f64, f64, f64)> = theirs""")
r("""+ e * bad.2]
                    }).collect();
                    let best = (0..each.len())""","""+ e * bad.2]
                    }).collect() };
                    let best = (0..each.len())""")
r("""                    let [gc, lc] = if habit {""","""                    let [gc, lc] = if let Some(x) = &answered { x.mean.map(|x| 0.98 * x) } else if habit {""")
r("""                    let v = WAITING.get().map_or(v, |c| {
                        let paid = PAID.get().unwrap();
                        let p = [c[(from * n + i) * w + wb], c[((n + i) * n + from) * w + wa]].map(|x| x as f64);""","""                    let v = WAITING.get().map_or(v, |c| {
                        let paid = PAID.get().unwrap();
                        let p = [c[(from * n + i) * w + wb], c[((n + i) * n + from) * w + wa]].map(|x| x as f64);
                        more = more.map(|x| x * (1.0 - p[0] - p[1]));""")
r("let better = paid[0] - paid[1] >= v[0] - v[1];","let habit = habit && answers.is_none();\n                    let better = paid[0] - paid[1] >= v[0] - v[1] + 0.98 * more[0];")
r("(false, true) if habit || paid[1] - paid[0] >= v[1] - v[0] =>","(false, true) if habit || paid[1] - paid[0] >= v[1] - v[0] + 0.98 * more[1] =>")
r("/// A turn of theirs: the game it is from,","""/// `Answer::Answers` for one position: what each pair of moves leads to (ours, theirs), how likely each is to begin with.
struct Answered {
    /// for each move of ours what we get and what they get against their last odds; the same over all of them
    each: Vec<[f64; 2]>,
    mean: [f64; 2],
    /// how much more than that the best move leaves us, and theirs them
    more: [f64; 2],
    odds: [Vec<f64>; 2],
}
fn answering(after: &[Vec<[f64; 2]>], ps: &[f64], qs: &[f64], slope: f64, rounds: u32) -> Answered {
    let one = |v: Vec<f64>| { let all: f64 = v.iter().sum(); v.into_iter().map(|x| x / all).collect::<Vec<f64>>() };
    let left = |p: &[f64], q: &[f64]| -> [Vec<f64>; 2] {
        [after.iter().map(|row| row.iter().zip(q).map(|(v, q)| q * (v[0] - v[1])).sum()).collect(),
         (0..q.len()).map(|j| after.iter().zip(p).map(|(row, p)| p * (row[j][1] - row[j][0])).sum()).collect()]
    };
    let (mut p, mut q) = (one(ps.to_vec()), one(qs.to_vec()));
    for _ in 0..rounds {
        let [u, t] = left(&p, &q);
        let next = |habit: &[f64], v: &[f64]| { let top = v.iter().copied().fold(f64::MIN, f64::max); one(habit.iter().zip(v).map(|(h, v)| h * (slope * (v - top)).exp()).collect()) };
        (p, q) = (next(ps, &u), next(qs, &t));
    }
    let [u, t] = left(&p, &q);
    let each: Vec<[f64; 2]> = after.iter().map(|row| [0, 1].map(|z| row.iter().zip(&q).map(|(v, q)| q * v[z]).sum())).collect();
    let mean = [0, 1].map(|z| each.iter().zip(&p).map(|(v, p)| p * v[z]).sum::<f64>());
    let top = |v: &[f64]| v.iter().copied().fold(f64::MIN, f64::max);
    Answered { more: [top(&u) - mean[0] + mean[1], top(&t) - mean[1] + mean[0]], each, mean, odds: [p, q] }
}

/// A turn of theirs: the game it is from,""")
open(p,'w').write(t)