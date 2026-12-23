//! The policy: a one-tick matrix search over a safe heuristic.
//!
//! Every turn we could take is given its own merits by the heuristic: staying inside the
//! zone, getting out of what is already in the air (planned over a frostburst's whole
//! fuse), keeping off walls a repulsor could slam us into, taking pickups when they are
//! cheap. With the opponent in view the exchange itself is then solved as a matrix game:
//! each of our turns against each movement the opponent could make, played on the exact
//! engine and a few ticks on, solved by regret matching. Out of
//! view, or with `search` off, the turn with the best worst case is taken ("safe-2").
//!
//! matrix-2 adds what the first ladder games taught: most wall slams there are a dash
//! to the opponent's side with a repulsor in the same tick. We now consider that turn
//! ourselves (`dash_slam`) and avoid tiles where it would work against us (`slam_risk`).
//!
//! matrix-3 looks a second tick ahead: the sixteen turns the first solve likes best are
//! played out with the next tick itself solved as a game (`deepen`). Deepening more
//! turns, or adding dodge-only ticks after the second, did not help.
//!
//! matrix-4 gives the opponent its close shot and its repulsor on both ticks. Replays of
//! the ladder games against bots rated 2100 and up showed why: most of their hits and
//! wall slams land the tick after we step, when we cannot move. A search that plays the
//! opponent's punishment on the second tick stops stepping into it.
//!
//! matrix-5 values the leaves of the search with a tempo evaluation fitted from 1,287
//! ladder replays (`victris_engine::tempo`): what it is worth, in hp over the next
//! twelve ticks of real games, to hold the step and the shot while the opponent does not.
//!
//! All numbers live in [`Playbook`], so a playbook for a named opponent can change them.
//! They were tuned in the arena and then confirmed against other bots. Two findings are
//! built into the defaults and deserve suspicion later, against stronger opponents: the
//! search does not model the opponent's attacks (doing so made it far too timid against
//! everything tried so far), and it plays its most likely turn instead of sampling.

use crate::tracker::Tracker;
use serde_json::Value;
use std::collections::VecDeque;
use std::time::Instant;
use victris_engine::geom::{add, chebyshev, octant, DIR_VEC, P};
use victris_engine::map::PadKind;
use victris_engine::observe::{can_see, View};
use victris_engine::rules::AttackKind;
use victris_engine::state::{FState, State, NO_BUFF};
use victris_engine::turn::RawTurn;
use victris_engine::Engine;

/// A named set of policy settings. One is chosen per match, by opponent.
#[derive(Clone, Debug)]
pub struct Playbook {
    pub name: String,
    /// `"maps": {"<map>": {...}}`: settings of one map, laid over the others when a match is played there
    /// (`Playbook::on_map`); here the whole settings of that map, as JSON.
    pub maps: std::collections::HashMap<String, Value>,
    /// what a ranged shot must be worth before it is fired (it costs the cooldown)
    pub fire_cost: f64,
    pub repulsor_cost: f64,
    pub frost_cost: f64,
    /// value of casting a frostburst on a visible opponent (it slows and forces a move)
    pub frost_value: f64,
    /// extra value of stunning, on top of the damage (a stun sets up a sure shot)
    pub stun_bonus: f64,
    /// weight of the average outcome next to the worst case
    pub average_weight: f64,
    /// weight of what the opponent could do to us if it guessed our tile
    pub threat_weight: f64,
    /// cost of stepping while the opponent is close (the step is our dodge)
    pub step_cost_near: f64,
    pub dash_cost: f64,
    /// distance we like to keep from a visible opponent
    pub preferred_distance: f64,
    pub distance_weight: f64,
    /// pull toward the current goal tile, per tile of walking distance
    pub goal_weight: f64,
    /// go for a health pad when this much hp is missing
    pub health_pad_missing_hp: i32,
    /// weight of damage already in the air that the turn leaves us unable to dodge
    pub incoming_weight: f64,
    /// cost of stepping within four tiles of an opponent whose shot is ready
    pub step_cost_under_fire: f64,
    /// choose turns by solving the tick as a matrix game (our turns against theirs)
    /// instead of taking the best worst case; only used while the opponent is in view
    pub search: bool,
    /// ticks each cell of the matrix is played forward, both sides only dodging
    pub rollout_ticks: i32,
    /// search: include the opponent's attacks among its options
    pub model_attacks: bool,
    /// search: play from the mixed strategy (true) or always its most likely turn (false)
    pub sample: bool,
    /// search: consider shots aimed where the opponent could step
    pub lead_shots: bool,
    /// search: give the opponent a shot at the tile we stand on among its options, on both
    /// ticks. Within two tiles such a shot lands the tick it is fired, so this is what
    /// makes the search respect a ready shooter at close range.
    pub model_shots: bool,
    /// search: ticks looked ahead for the turns in contention (2, or 3 with time to spare)
    pub depth: u32,
    /// search: how many of our turns may get the third tick
    pub deep3_rows: usize,
    /// search: at inner nodes, how many of each side's likeliest turns go a tick further
    pub inner_rows: usize,
    pub inner_cols: usize,
    /// search: think-time cap per decision in ms for the third tick (0 = no clock: always
    /// finish, which keeps arena runs repeatable)
    pub think_ms: u64,
    /// search threads
    pub threads: usize,
    /// search: hard limit in ms on the second tick's deepening; turns not reached by then
    /// are left out of the choice
    pub hard_ms: u64,
    /// search: in rollouts, each side takes the hit the other cannot avoid (a close shot
    /// or a slam on a fighter that cannot move), instead of only dodging
    pub rollout_punish: bool,
    /// value of closing in while the opponent's shot is on cooldown and ours is ready,
    /// per tile gained: the proactive half of the tempo game
    pub press_bonus: f64,
    /// search: how much of each turn's value comes from a plain opponent (stands still
    /// `prior_hold` of the time, otherwise steps at random, never attacks) instead of the
    /// solved one. 0 = pure game solution.
    pub prior_weight: f64,
    pub prior_hold: f64,
    /// the plain opponent of `prior_weight` is replaced by the measured one: how the strong
    /// bots on the ladder really move and attack in the opponent's situation (`oppmodel`)
    pub prior_model: bool,
    /// walk to a power pad early enough to be standing there when it appears, instead of
    /// setting out three ticks before. Replays: the strong bots are on the first power pad
    /// at tick 23 (it appears at tick 20) and took it in 39 of our 50 games against them;
    /// they average 1.64 power pads a game against us to our 0.54.
    pub pad_race: bool,
    /// what ending a turn on a power pad that is there (or appears next tick) is worth, in
    /// hp, while we have no buff; above 0 we also stop yielding a pad just because the
    /// opponent is nearer, and walk to a pad goal with more weight. Today's replays: in
    /// our games against the top group they take 1.75 power pads a game and we 0.40, and
    /// a buffed Shelbot3 took us from 118 hp to 21 in six ticks while we stood one tile
    /// from the second pad. The buff is damage x3/2 for 50 ticks.
    pub pad_bonus: f64,
    /// above 0, the turn comes from the tree search for both sides (`victris_engine::mcts`)
    /// run for this many milliseconds, with none of the hand-set terms of this file. Used
    /// while the opponent is in view; out of view the old policy looks for it.
    pub tree_ms: u64,
    /// ticks the tree search looks ahead
    pub tree_depth: u32,
    /// weight of the fitted judgment of positions at the tree's leaves (0 = off; with it
    /// on, the fixed value per buff tick is dropped, since the judgment covers it)
    pub tree_value: f64,
    /// the tree search also runs with the opponent out of sight, on the tracker's best guess
    /// of where it is, for this many ticks after it was last seen (0 = only in view)
    pub tree_fog: i32,
    /// which generation of the judgment the tree search uses (0 = the latest)
    pub tree_gen: u32,
    /// the tree search may lead its shots (aim where the opponent could step) when standing still
    pub tree_lead: bool,
    /// the tree search's play-out at a leaf also plays a wall slam that is there for the taking
    pub tree_slam: bool,
    /// the tree search's priors come from its own choices instead of the ladder bots'
    pub tree_own_priors: bool,
    /// the tree search considers dash + repulsor from beyond the repulsor's reach (both sides)
    pub tree_dash_burst: bool,
    /// the tree search expects the opponent's standing shots to lead (aim where we could
    /// step), without leading ours
    pub tree_lead_them: bool,
    /// visits a new position in the tree gets before its move lists are made (0 = at once)
    pub tree_expand_at: u32,
    /// the most positions one search's tree may hold (0 = no limit)
    pub tree_max_nodes: u32,
    /// not 0: our turn comes from solving the root as a matrix game over each side's this
    /// many most visited turns (one search thread only), instead of the most visited turn
    pub tree_solve: u32,
    /// weight of the win-probability judgment at the tree's leaves (hp per unit of 2p - 1)
    pub tree_net: f64,
    /// The win-probability network as the whole leaf, in hp (`mcts::Config::net_hp`): 1.0 replaces
    /// the hp count and the judgment at the end of the play-out with the network's verdict.
    pub tree_net_hp: f64,
    /// The hp-to-come network as the leaf's judgment (`mcts::Config::net_value`), with this weight.
    pub tree_net_value: f64,
    /// Cap in hp on that network's term (`mcts::Config::net_cap`; 0: none).
    pub tree_net_cap: f64,
    /// not 0: while either fighter holds the power buff, the tree searches this deep and plays
    /// out `tree_quiet_buff` ticks at its leaves, so it sees the buff's 50 ticks run out
    pub tree_depth_buff: u32,
    /// keep the search tree between ticks: the branch the game went into seeds the next
    /// tick's search (one thread, in view only)
    pub tree_reuse: bool,
    /// Plans as moves in the search (`mcts::Config::plans`, part 4); with `tree_reuse` the kept tree loses only positions under old plans.
    pub tree_plans: bool,
    /// Plans in the leaf's play-out instead of the tree (`mcts::Config::plan_playout`, part 4 second design).
    pub tree_plan_playout: bool,
    /// The win-chance leaf with this scale (`mcts::Config::win_shape`; 0: off).
    pub tree_win_shape: f64,
    /// hp for a slam threat held at the leaf, and for being loaded (`mcts::Config::slam_value`, `loaded_value`).
    pub tree_slam_value: f64,
    pub tree_loaded_value: f64,
    /// The heal race at the leaf (`mcts::Config::heal_value`).
    pub tree_heal_value: f64,
    /// Judgment row per phase of the game (`mcts::Config::phase_gens`), e.g. [16, 17, 18, 19, 20]; empty: off.
    pub tree_phase_gens: Vec<usize>,
    /// The strategy layer's weight (`mcts::Config::strategy`; 0: off).
    pub tree_strategy: f64,
    /// Score only our own plan at the leaves (`mcts::Config::strategy_side` = our seat), not the opponent's.
    pub tree_strategy_own: bool,
    /// Share of the move prior for turns whose repulsor slams the opponent if it holds
    /// (`mcts::Config::slam_prior`; 0: off; measured on the ladder: 0.228).
    pub tree_slam_prior: f64,
    /// Per-mode goal worth (`mcts::Config::strategy_w`), five numbers; empty: off.
    pub tree_strategy_w: Vec<f64>,
    /// Share of the prior steered toward each side's mode goal near the root (`mcts::Config::strategy_prior`; 0: off).
    pub tree_strategy_prior: f64,
    /// A training opponent's style: our own mode all game, one of `strategy::MODE_NAMES`
    /// ("power pad", "press", "engage", "disengage", "kite"); empty (the default): the mode the
    /// position calls for. Needs `tree_strategy` (or `tree_strategy_w`) and `tree_strategy_own`.
    /// Never set on the ladder bot: it is for bots that play one style on purpose.
    pub tree_strategy_force: String,
    /// Correct move lists by the class table fitted on 2400+ ladder bots (`mcts::Config::calib`).
    pub tree_calib: bool,
    /// Read the power-pad spawn fight move by move (`mcts::Config::deadline_k`; 0: off).
    pub tree_deadline_k: u32,
    /// Lines reaching a power pad's first tick up are read this many ticks further (`mcts::Config::deadline_ext`; 0: off).
    pub tree_deadline_ext: u32,
    /// Learned turn model file (`turnfeat`) for both sides' priors (`mcts::Config::turn_w`); empty: off.
    pub tree_turn_model: String,
    /// Raw-board judgments by map: a folder holding <map>.json (`rawnet`); empty: off.
    pub tree_raw_dir: String,
    /// A folder of networks for the learned search (`pvsearch`), one `<map>.json` each, written
    /// by `aztrain`. When set and the map has one, that search decides alone while the opponent
    /// is in sight: the network's win chance at the end of every line, its move shares to choose
    /// where to look, no play-out and no hp sum. Empty (the default): off.
    pub tree_pv_dir: String,
    /// With `tree_pv_dir`: a directory of networks (`<map>.json`) of an opponent whose network
    /// is known; the learned search takes the opponent's turn shares from that network and
    /// keeps its own for our turns and for the values (`Search::model_opponent`). For an
    /// exploiter learning to beat one frozen bot (tools/exploit.sh): as its own network
    /// learns from its own turns, it stops being a picture of how the frozen bot chooses.
    pub tree_pv_model_dir: String,
    /// With `tree_pv_dir`: the learned search also decides while the opponent is out of sight
    /// (about half of all ticks on columns-21 and pillars-21 in ladder games), searching from
    /// the tracker's guess at where it stands; with `tree_fog_samples` over 1, one search for
    /// each of that many guesses, our turns pooled. Off (the default): out of sight the plain
    /// tree search decides if `tree_fog` allows it, else the hand-written policy.
    ///
    /// Leave it off. Measured with the generation 5 network on columns-21 (arena, fog, 20 ms a
    /// turn, two runs of 40 games) against the same bot without it: 14-23-3 and 18-16-6. (The
    /// second run was meant to be told the true hidden state and was not: `ARENA_ORACLE` takes
    /// the arena's own names, A or B, and was given the file's.) The tracker's guess is a ghost
    /// that stands still where the opponent was last believed to be, and this search took 0.8
    /// power pads a game to the hand-written policy's 3.8. `tree_pv_fog_ticks` is the version
    /// with guesses that move as the search expects the opponent to.
    pub tree_pv_fog: bool,
    /// With `tree_pv_dir`: the learned search keeps deciding for this many ticks after the
    /// opponent goes out of sight, over its own guesses of where the opponent now stands. The
    /// guesses start from what the search itself expected of the opponent on the last tick in
    /// sight (the shares of its visits at the root, pondering included), are moved on each
    /// hidden tick by what the search of that guess expects, and those we would be seeing are
    /// dropped; the `tree_pv_fog_guesses` likeliest are searched, the time shared by their
    /// weight, and our turns pooled by those weights. 0 (the default): off, the hand-written
    /// policy plays every hidden tick.
    ///
    /// Why: on columns-21 half the wall slams the live bot took (foot-soldier v29, 91 ladder
    /// games, Nov 22) landed within 3 ticks of the opponent stepping out from behind a column
    /// it had been behind for 10 ticks or fewer; it was last seen 3 or 4 tiles away, and in 88%
    /// of those the hand-written policy had just spent our step, in 60% walking us toward it.
    ///
    /// Measured at 10 (arena, sight blocked by walls, columns-21, generation 12 network, 40 ms
    /// a turn, against the same bot without it): 29-9-2, 30-9-1 and 29-7-4, 88-25-7 over the
    /// three runs. The likeliest guess is the opponent's true tile on 43% of those ticks and
    /// within one tile on 72%, against 20% and 61% for the tracker's standing ghost. Told the
    /// true hidden state instead (`ARENA_ORACLE=A`) the same bot scores 35-5-0, so better
    /// guesses are worth more still.
    pub tree_pv_fog_ticks: u32,
    /// The tracker reads where a hidden opponent stands off its own shots (`Tracker::shot_origin`).
    pub track_shot_origin: bool,
    /// `Tracker::heard_shot`: a shot we are told of but cannot see, fired as the opponent stepped into view, flies on in our picture.
    pub track_heard_shot: bool,
    /// Every guess gets what is known of the hidden opponent's guns and power-up (the tracker's, from its shots and blasts in view
    /// and with `track_unseen`), in place of those of a fighter that has not attacked since it went out of sight.
    pub tree_pv_fog_timers: bool,
    /// `Tracker::unseen_deeds`: the opponent's timers and the pads it took while out of sight are
    /// worked out from what is shown afterwards.
    pub track_unseen: bool,
    /// `Tracker::healing`: a hidden opponent gets what the pads it walks onto give, in every guess for itself, and a pad seen
    /// empty that we did not take tells what it got. Without it, it keeps the hp it was last seen with. Needs `track_unseen`.
    pub track_healing: bool,
    /// With `tree_pv_fog_ticks`: the maps it applies on; empty (the default): every map. On
    /// arena-21 the fixed window lost its real-bot gate (10-21-5) while it won on columns-21
    /// (27-8-1) and pillars-21 (35-13-4): guesses at a hidden opponent are much worse on the
    /// open map.
    pub tree_pv_fog_maps: Vec<String>,
    /// With `tree_pv_fog_ticks`: how many guesses at the hidden opponent are searched (1 to 8).
    pub tree_pv_fog_guesses: u32,
    /// With `tree_pv_dir`: the learned search also decides the ticks before the opponent is
    /// first seen, over its guesses as under `tree_pv_fog_ticks` (on every map with a network,
    /// whatever `tree_pv_fog_maps` says). The first guess is the opponent on its spawn, which
    /// is known; each later one is moved on by what the search of the guess before expected.
    /// Off (the default): the hand-written policy plays those ticks, as it always has.
    ///
    /// Why: `tree_pv_fog_ticks` counts from the last tick in sight, and before first sight
    /// there is none, so the opening was left to the hand-written policy: 6 to 10 ticks on
    /// arena-21 and 12 to 24 on columns-21 and pillars-21, which is the whole walk to the two
    /// power pads that appear at tick 20. In foot-soldier's ladder games of Nov 22 it took
    /// neither of those two pads in 33% of games on columns-21 and 31% on pillars-21, against
    /// 2% and 6% for Slopracle. What this is worth depends on a network that has learned the
    /// walk to the pads; measure it with one.
    pub tree_pv_open: bool,
    /// For self-play between two copies of the bot only (0 = off, the live setting): the
    /// learned search's turn is drawn in proportion to the visits each turn got, on every tick
    /// before tick 12 and with this chance on every later one, as `azgen` does. Without it two
    /// copies of the bot play the same game every time. `tree_pv_wander_seed` tells the two
    /// copies' draws apart.
    pub tree_pv_wander: f64,
    pub tree_pv_wander_seed: u64,
    /// For lesson games only (0 = off, the live setting): the share of the root's turn weights
    /// spread evenly over every turn on offer (`PvConfig::even_root`), as `azgen --wide`: the
    /// search then tries turns the network thinks little of, so a network can be taught a
    /// turn it has never been shown (a shot from cover, say). `azgen` plays with 0.25.
    pub tree_pv_wide: f64,
    /// For lesson games only: the chance, on a tick with the opponent out of sight, that the
    /// fighter sets out on a walk it would not choose: to a pad's tile or to where it believes
    /// the opponent stands, for up to 30 ticks (until it arrives or the opponent comes in
    /// sight). A fighter that is powered always walks at the opponent, and one that arrives on
    /// a pad powered goes on to the opponent: a power-up pays only when it is used. On those ticks it sends, of the turns its search offered, the most visited one
    /// whose step brings it nearest the goal. The search's own shares are still what the lesson
    /// saves, so the walk teaches no turns: it only takes the game to positions a learner that
    /// stands still out of sight never reaches, whose results then teach the value. 0 = off.
    pub tree_pv_roam: f64,
    /// For lesson games only: the walks of `tree_pv_roam` to a pad are also set out on, and gone
    /// on with, while the opponent is in sight (the walks at the opponent stay as they were: out
    /// of sight only). On the open map (arena-21) the opponent is in sight on
    /// nine ticks in ten, so without this the walks hardly ever happen there: the learner then
    /// never sees what a walk to a pad lying 6 to 8 tiles away is worth, and never makes one
    /// (2026-12-16: songbirdx_com heals 67 hp a game on that map against our 48, hits level).
    pub tree_pv_roam_seen: bool,
    /// For lesson games only, a bot forced to one style (the pad-taker): the walks of
    /// `tree_pv_roam` are not set out on at random any more. The fighter sets out for a pad that
    /// is about to come back, so as to stand on it as it appears: the one it can have soonest
    /// of those not out yet, inside the zone, at most 6 steps away (a health pad only when it is
    /// short of 20 hp or more, a power pad only when it is not powered; `tree_pv_roam_pads`
    /// "health" or "power" keeps it to one kind; `tree_pv_roam_reach` for another distance),
    /// once the pad comes back within the ticks the walk takes plus 2 (`tree_pv_roam_early`);
    /// and it waits on the tile until the pad is there. A pad that is lying
    /// out is left to the search (those songbirdx_com takes no more often than we do).
    /// `tree_pv_roam` is then the chance that it sets out on a tick it could (1 = every time).
    /// No walks at the opponent. Why: songbirdx_com's lead in pads
    /// is pads taken as they appear (2026-12-17, per game against our two bots: health pads
    /// 0.58 to 0.61 on every map against our 0.17 to 0.34, power pads on pillars-21 1.43
    /// against 0.36), while a fighter walking to pads at random times loses (the live bot with
    /// `tree_pv_roam` 0.02 in sight scored 19.2% of 200 games against itself without).
    pub tree_pv_roam_timed: bool,
    /// With `tree_pv_roam_timed`: "health" or "power" keeps the walks to pads of that kind.
    pub tree_pv_roam_pads: Option<PadKind>,
    /// With `tree_pv_roam_timed`: the most steps away a pad may be for the fighter to set out
    /// for it (6 unless given), and how many ticks before it must it sets out (2 unless
    /// given; 0: it arrives on the tick the pad appears and never stands waiting).
    /// songbirdx_com does not wait on the tile: in 83 health pads it took as they appeared on
    /// arena-21 it stood 3.0, 2.5, 1.7, 1.4 and 0.9 tiles off at 6, 4, 2, 1 and 0 ticks before,
    /// and was on the tile a tick early in 12% of them.
    pub tree_pv_roam_reach: i32,
    pub tree_pv_roam_early: i32,
    /// For lesson and yardstick games only, a forced style (as `tree_pv_roam_timed` is one for
    /// the pads): the dash shot songbirdx_com makes its whole open-map damage lead with (a dash
    /// of 3 tiles and a ranged shot in the same tick lands in that tick from 4 or 5 tiles, and
    /// a fighter whose move is on cooldown cannot step out of it). On a tick where the opponent
    /// cannot step, stands 3 to 6 tiles off and this fighter's dash and ranged attack are both
    /// ready, it sends the dash with a shot at the opponent's tile that takes hp off an opponent
    /// standing still, with this chance (1 = every time; 0 = off). See `pv_snipe`.
    pub tree_pv_snipe: f64,
    /// With `tree_pv_snipe`: only dashes that end at least this many tiles from the opponent
    /// (0 = any). The repulsor reaches 1 tile: a forced dash that ends beside the opponent is
    /// paid back at once (always-sniper v the live bot at 3,200 lines: 3.8 hp a tick taken at
    /// 0 to 1 tiles); songbirdx_com ends 2 tiles off in three of five of its dash shots that hit.
    pub tree_pv_snipe_gap: i32,
    /// For the arena only: after each decision of the learned search, this many more lines
    /// under the turn it sent (`pv_ponder`), standing in for the live bot's wait for the next
    /// tick. 0 (the default): none. A live session ponders by time instead.
    pub tree_pv_ponder: u32,
    /// The final turn as the game it is, with the opponent in sight (`mixturn`): this share (0 to 0.5) of each tick's search is held back and spent on
    /// pairs of turns, our most searched ones against the opponent's. Where an opponent that knew our most visited turn could take `tree_pv_mix_gain` or
    /// more by it, the turn is drawn from the solved table; everywhere else the most visited one is sent as before. 0: off.
    pub tree_pv_mix: f64,
    /// With `tree_pv_mix`: from what gain on (a result from -1 to 1: .05 is two and a half points of the chance to win).
    pub tree_pv_mix_gain: f64,
    /// With `tree_pv_mix`: the lines every pair is to have (`mixturn::How::floor`).
    pub tree_pv_mix_lines: u32,
    /// With `tree_pv_mix`: how far to count on being read, from 0 to 1 (`mixturn::How::read`).
    pub tree_pv_mix_read: f64,
    /// The learned search's turn chosen by `pvsearch::Search::weigh`: this share (0 to 0.5) of
    /// each tick's search is held back and spent setting our likely turns against the
    /// opponent's turns, pair by pair; the turn that does best is sent in place of the most
    /// visited one. 0: off.
    pub tree_pv_weigh: f64,
    /// With `tree_pv_weigh`: how much of the opponent's play our turns are set against is
    /// what the search expects of it; the rest is its one best answer to our usual play.
    /// 1 (the default): all expectation. Against the turns real bots played, guarding
    /// against that answer as well (0.5) chose worse than the plain search on both maps
    /// tested, and all expectation chose a little better.
    pub tree_pv_trust: f64,
    /// Threads for the learned search and its pondering (`pvsearch::Search::iterate_threads`):
    /// one owns the tree, the others play turns out and read the new positions. 1 (the
    /// default): the search as it was, line for line. More gives more lines in the same time
    /// when the machine has cores to spare (measured on four cloud cores: 1.3 to 1.45 times
    /// on two threads, 1.7 to 2.0 on three, 1.85 to 2.3 on four), each line worth what one
    /// thread's is. The weighing of `tree_pv_weigh` stays on one thread. The threads are
    /// plain threads started each tick; they spin while they wait, so they need cores of
    /// their own.
    pub tree_pv_threads: u32,
    /// Lead shots for the learned search (`pvsearch::Search::lead`): once this many lines ran
    /// through the root, each fighter's most searched shots get copies aimed at the tiles the
    /// other fighter could be on after its move, for us to fire and for the opponent to fire
    /// at us. 0 (the default): every shot is aimed at the tile the other stands on.
    pub tree_pv_lead: u32,
    /// How hard the network's shares pull the learned search away from what it found good so far (`PvConfig::c`). 0: the search's own, 1.5,
    /// set for networks a tenth as large.
    pub tree_pv_pull: f64,
    /// With `tree_pv_lead`: so many more aims for each of those shots, along any line it can fly (`PvConfig::rays`). 0: none.
    pub tree_pv_rays: u32,
    /// With `tree_pv_lead`: so many of the most searched frost throws are on offer at the tiles around the opponent too (`PvConfig::frosts`). 0: none.
    pub tree_pv_frosts: u32,
    /// The learned search offers shots and frost bursts at a fighter out of sight too
    /// (`pvsearch::PvConfig::blind`), for us and for the opponent: it may fire at where a
    /// hidden opponent stands or steps out, and it sees the opponent may do the same to us
    /// behind a wall. Off (the default): an attack only at an opponent in sight.
    pub tree_pv_blind_shots: bool,
    /// Whether the learned search expects the opponent to fire at us out of sight; unset: the
    /// same as `tree_pv_blind_shots`. For measuring the two halves apart.
    pub tree_pv_blind_theirs: Option<bool>,
    /// The learned search offers the shot at a fighter that is out of sight but that a ray
    /// can reach past a corner (`pvnet::turns_full`): sight runs between tile centres, a shot
    /// hits any tile it passes through. `tree_pv_corner_shots` gives them to our own fighter,
    /// `tree_pv_corner_theirs` to the opponent in the tree (the same unless set), so the
    /// search also knows where it can be hit. Off (the live setting until gated).
    pub tree_pv_corner_shots: bool,
    pub tree_pv_corner_theirs: Option<bool>,
    /// With the shots past a corner: where no straight ray reaches the hidden opponent's tile,
    /// the shot that gets there off one wall is on offer too (`MapData::shot_aim_off_wall`), for
    /// whoever has the shots past a corner. On columns-21 and pillars-21 that covers most of the
    /// tiles within sight radius that no straight ray reaches.
    pub tree_pv_wall_shots: bool,
    /// With the shots off a wall: a frost burst at a fighter out of sight is on offer too, at its
    /// tile where a step brings that into view, else beside it where the blast takes it in
    /// (`MapData::throw_aim`), on the maps and for the fighters that have those shots.
    pub tree_pv_unseen_frost: bool,
    /// The searches over guesses at a hidden opponent have the shots ahead of a moving target too
    /// (`tree_pv_lead`), as the search at an opponent in sight has.
    pub tree_pv_unseen_lead: bool,
    /// With `tree_pv_unseen_lead`: shots at every tile an opponent out of sight can be on after its own turn, past corners and off a wall, however
    /// far off, also where no line reaches the tile it stands on now (`PvConfig::lanes`).
    pub tree_pv_unseen_lanes: bool,
    /// With `tree_pv_unseen_lanes`: a step's shots at an opponent out of sight are first shared out by their odds to hit over their flight
    /// (`PvConfig::odds`: 1, or 2 with the opponent getting out of the way of a shot it sees). 0: by where it goes this tick, as before.
    pub tree_pv_unseen_odds: u32,
    /// The frost burst is on offer wherever the rules take it, seen from the tile the turn ends on (`PvConfig::reach`): also when
    /// a step nearer brings an opponent 8 tiles off into its range. Without it the range counts from the tile the turn begins on,
    /// and that throw is never considered.
    pub tree_pv_frost_reach: bool,
    /// Two kinds of turn the search's lists left out are on offer (`PvConfig::whole`): the shot or frost with the dash that brings
    /// a hidden opponent into view, and the step onto the opponent's own tile, plain or with the repulsor.
    pub tree_pv_whole_list: bool,
    /// In the search whoever sees a shot that would hit it where it stands gets out of its way when a step or dash can, for either fighter
    /// (`PvConfig::dodge`). Without it the network's shares leave many such hits standing, and the search counts on more of them than come.
    pub tree_pv_dodge: bool,
    /// With `tree_pv_dodge`: nor does it step or dash into the line of a shot it sees, where it could not get out again in time (`PvConfig::dodge_into`).
    pub tree_pv_dodge_into: bool,
    /// While the opponent is out of sight and we can't act ourselves (a dash under way, stunned), a short search (an
    /// eighth of the time or lines) still moves the guesses at it on. Without it every dash of ours makes the bot
    /// forget them: the next guess starts again from where the opponent was last seen.
    pub tree_pv_carry: bool,
    /// A wall push that lands in this very turn whatever the opponent, in sight, does
    /// (`searcher::sure_push`) is played in place of the learned search's turn when the engine
    /// says it wins at least this many hp more in the turn, in the worst case. 0: off.
    pub sure_push: i32,
    /// `sure_push` also with a dash of ours, which costs more than it wins.
    pub sure_push_dash: bool,
    /// The searcher: a file of winning setups for every map it knows, `{setups}/{map}.jsonl`
    /// (`setupbook`). Empty: off.
    pub setups: String,
    /// The strategy layer (`crate::strategy`): the learned search's root is held to the moves that do at most this many
    /// hp less for the plan of the phase than the best one. 0: off.
    pub plan_within: f64,
    /// And what every hp a move is behind the best costs it, of the network's value. 0: off.
    pub plan_price: f64,
    /// (`crate::dark`) On turns out of the other's sight: what every hp a move loses on average to its shots from there costs
    /// it, of the network's value. 0: off.
    pub unseen_price: f64,
    /// (`crate::dark`) On those turns the move of least risk is played among those with at least this share of the lines of the
    /// most searched one. 0: off.
    pub unseen_near: f64,
    /// what a hp saved from their shots out of sight may cost by the search's results (see `dark`)
    pub unseen_worth: f64,
    /// (`crate::dark`) With one of those two: how much going after the other or exploring counts beside the risk. 0: off.
    pub unseen_seek: f64,
    /// (`crate::dark`) With one of those two: a file with what every position is worth from there on (`stillworth`). "": off.
    pub unseen_still: String,
    /// (`crate::dark`) A folder with the setups lists (MAP-12hp.pack, MAP-5hp.pack): on turns out of the other's sight a move is changed where another one
    /// leaves the other at least a hp less of these setups. Works alone, whatever the others are. "": off.
    pub unseen_open: String,
    /// (`crate::dark`) With `unseen_open`: the ways are priced with what they bring too, the pads, finding the other or looking out by the plan (`seek`), and
    /// meeting it with the better dash.
    pub unseen_goals: bool,
    /// (`crate::dark`) The same folder, for turns in sight: a step of the search's own is changed where another one is `SEEN_OPEN` hp less open to the setups on
    /// those lists and gives nothing up. A switch of its own. "": off.
    pub seen_open: String,
    /// (`crate::dark`) The same folder: in sight, a setup of those lists that is on for us is played, by the shares it was solved with, whatever the search says.
    /// For an opponent that takes what we leave open, as songbird does. "": off.
    pub take_open: String,
    /// (`crate::dark`) With one of the first two: a blind shot at the best aim from this chance of a sure hit on. 0: off.
    pub unseen_fire: f64,
    /// How many ticks ahead the searcher looks for ways into setups.
    pub plan_ticks: usize,
    /// A setup that is on and best for the plan is started with its own turn when it wins at least this many hp more than
    /// moving on does; 0: it is left to the search.
    pub plan_starts: f64,
    /// Every weight of the plans times this one, in the order of `plan::NAMES`; empty: as they are.
    pub plan_terms: Vec<f64>,
    /// The three layers in place of the search on every tick with the opponent in sight (`crate::layers`): the folder with
    /// their tables. Empty: off.
    pub layers: String,
    /// The milliseconds its exact solver gets, on so many cores, and the ticks gone through with the weapons' real waits.
    pub layers_ms: u32,
    pub layers_threads: usize,
    pub layers_deep: usize,
    /// The same setups inside the learned search, in every position of its tree where the two see each
    /// other (`pvsearch::Tactics`): what an hp of one that is on adds to the network's value, before the
    /// `tanh` (0.008 is what real games say), and the share of the turn weights its own turns get. Only
    /// the search on the processor has it. 0: off.
    pub setup_value: f64,
    pub setup_share: f64,
    /// The maps the shots past a corner and off a wall are played on; empty (the default): every
    /// map. On a map left out both fighters in the tree attack only what they see, as with the
    /// two switches off.
    pub tree_pv_corner_maps: Vec<String>,
    /// The learned search reads every position as each fighter knows it
    /// (`pvsearch::PvConfig::known`): a hidden opponent as it was when last seen and the ticks
    /// since, in our own reading and in the reading the tree's opponent has of us. For the
    /// networks taught that way (`aztrain --known 1`); the networks before them read the
    /// opponent's true tile and must be searched with this off.
    pub tree_pv_known: bool,
    /// with blind shots on, the searches over guesses at a hidden opponent offer shots at every
    /// guess's tile (up to three), not only their own guess's, so their shares pool
    pub tree_pv_blind_spread: bool,
    /// With `tree_pv_dir`: on a tick with the opponent out of sight that the learned search does
    /// not decide over its guesses (`tree_pv_fog_ticks` has run out, or the opponent has not
    /// been seen yet and `tree_pv_open` is off), walks are tried instead of the hand-written
    /// policy: to every tile we can reach in this many ticks, on the exact engine, against the
    /// places the opponent may stand, each walk scored by the network's value of the positions
    /// along it. We take the first step of the best walk. Nothing says where to go: a pad, the
    /// zone, toward or away from the opponent are wherever the network's value is highest.
    /// 0 (the default): off.
    ///
    /// Why: with the opponent hidden and far the learned search's lines are a few ticks long,
    /// every turn scores the same and it stands still (measured Nov 23: the same value within
    /// 0.005 for every turn with the walk to anything worth having 8 or more ticks long).
    pub tree_pv_plan: u32,
    /// With `tree_pv_plan`: how many places the opponent may stand each walk is tried against
    /// (the tracker's standing guess, and tiles spread over the ones it can still be on).
    pub tree_pv_plan_places: u32,
    /// With `tree_pv_plan`: the maps it is on for; empty (the default) means every map. A
    /// network has to have learned from games played under fog for the walks to be worth
    /// having (measured on pillars-21, Nov 23), and that is so map by map.
    pub tree_pv_plan_maps: Vec<String>,
    /// The most positions the learned search's tree holds (`pvsearch::PvConfig::max_nodes`);
    /// 400,000 by default. The tree is kept from tick to tick and grown by pondering, so at
    /// long thinking times it is this full for most of a match: a position takes about 3 kB
    /// with its turn lists made and 0.5 kB without, on several threads all are made. When
    /// it is full the half the fewest lines ran through is dropped.
    pub tree_pv_nodes: u32,
    /// A folder of bigger networks (`<map>.json`) for the learned search with the opponent in
    /// sight, read on the GPU in batches (`Search::iterate_batched`, `crate::gpu`). On a map it
    /// has none for, until it is open, and whenever the GPU does not answer in time, the search
    /// is today's with the network of `tree_pv_dir`, inside the same think time. On
    /// `tree_pv_gpu_threads` cores. Not with `tree_pv_known` or `tree_pv_model_dir`. Empty (the
    /// default): off.
    pub tree_pv_gpu_dir: String,
    /// With `tree_pv_gpu_dir`: lines under way at once (each is chosen without the results of
    /// the others); a batch goes to the GPU at a quarter of them (or `tree_pv_flight_batch`).
    pub tree_pv_flight: u32,
    /// With `tree_pv_gpu_dir`: positions a batch goes to the GPU at. A guess that runs with fewer
    /// lines under way than `tree_pv_flight` has its batches smaller by as much. 0 (the default):
    /// a quarter of the lines under way.
    pub tree_pv_flight_batch: u32,
    /// With `tree_pv_gpu_dir`: batches out at the GPU at once, 1 to 6 (2, the default). With few
    /// lines under way, more and smaller ones leave the processor less to wait for.
    pub tree_pv_flight_out: u32,
    /// With `tree_pv_gpu_dir`: what a line under way counts as for the turns it took, from 1 (a
    /// lost game, the default) to 0 (their result so far) (`Batching::loss`).
    pub tree_pv_flight_loss: f64,
    /// With `tree_pv_gpu_dir`: a line under way counts as the average result of the pair of turns
    /// it took, one that waited for another's position starts again from the root, and only so
    /// many are under way through a new position at once (`Batching::by_pair`, `again` and `cap`,
    /// at 1). Off (the default): as `tree_pv_flight_loss`
    /// says, turn by turn. Meant for a `tree_pv_flight_loss` of 0.
    pub tree_pv_flight_pairs: bool,
    /// With `tree_pv_gpu_dir`: the most positions its tree holds (`tree_pv_nodes`): it gets
    /// about as many new ones a tick as it runs lines, 100,000 and more.
    pub tree_pv_gpu_nodes: u32,
    /// With `tree_pv_gpu_dir`: processor cores a search on the GPU uses, in sight, out of sight and
    /// pondering (1, the default, to 4): one chooses the lines, the others play their last turns
    /// and prepare the batches. The most: `crate::gpu::CORES` can hold a search to fewer, also
    /// part-way through a move. `tree_pv_threads` stays for the searches that are not on the GPU.
    pub tree_pv_gpu_threads: u32,
    /// With `tree_pv_gpu_dir`: the searches over guesses at a hidden opponent (`tree_pv_fog_ticks`)
    /// read the big network on the GPU too (on, the default), or stay with the network of
    /// `tree_pv_dir`.
    pub tree_pv_gpu_guess: bool,
    /// With `tree_pv_gpu_dir`: the whole search but its tree runs on the GPU (`crate::gpuflow`), in
    /// sight, over guesses (with `tree_pv_gpu_guess`) and pondering. Its lines under way count as
    /// with `tree_pv_flight_pairs`, and it takes one core; the settings of `tree_pv_flight` and
    /// `tree_pv_gpu_threads` are for the search without this one. That one plays wherever `gpuflow::seat` has no store to give, and inside
    /// the same think time when the GPU falls silent part-way. Not with `tree_pv_known`,
    /// `tree_pv_model_dir` or `tree_pv_weigh`. Off by default.
    pub tree_pv_flow: bool,
    /// With `tree_pv_flow`: positions its store has room for, about 1 kB of the GPU's memory each
    /// (1,000,000, the default: 1 GB for the process). A tick takes one or two for every line. With
    /// less than another tick's room left, those most lines went through (300,000, at most a quarter
    /// of the store) are moved together in the wait for the next tick; where the store holds less
    /// than about one and a half ticks' worth that takes the search's own time too.
    pub tree_pv_flow_nodes: u32,
    /// With `tree_pv_flow`: how many lines may be under way at once (1,024, the default; 16 to 2,048).
    /// More of them fill larger batches, and a search of few lines chooses worse for it.
    pub tree_pv_flow_waiting: u32,
    /// With `tree_pv_flow`: a position that several ways lead to is in the tree once, and the lines that
    /// came by any of them count for all (`FlowHow::join`, 1 or 2). 0: each way has its own copy.
    pub tree_pv_flow_join: u32,
    /// With `tree_pv_flow`: boards whose numbers from the network the GPU keeps, so that a position that looks to the network
    /// like an earlier one skips it (`FlowHow::known`): 0 none, else a power of two, 160 bytes of the GPU's memory each. At
    /// half a million a third to half of all boards are spared.
    pub tree_pv_flow_known: u32,
    /// With `tree_pv_flow`: up to so many lines go down the tree as one, one for every `tree_pv_flow_heavy` lines (128) that both
    /// turns they take have had (`FlowHow::together`, 1 to 32). 1, the default: each by itself.
    pub tree_pv_flow_together: u32,
    pub tree_pv_flow_heavy: u32,
    /// With `tree_pv_flow`: so many batches wait on the GPU ahead of time, written down by a thread of its own, and the search
    /// only gives the word for each (`FlowHow::armed`, up to 24; 12 is what was measured). 0, the default: none.
    pub tree_pv_flow_armed: u32,
    /// With `tree_pv_flow`: the GPU goes down the tree as well, so many lines at once at most (0, the default: it does not; up to
    /// 32,768, of which many find no room on their way: 16,384 is what was measured). Its store wants room for 4,000,000 positions
    /// (`tree_pv_flow_nodes`, about 700 bytes each); of the other settings only `tree_pv_flow_out` and `tree_pv_flow_known` count
    /// then (`victris_gpusearch::wave`).
    pub tree_pv_waves: u32,
    /// With `tree_pv_waves`: who reads the network beside the GPU. 0: nobody, 1: the search's core while it would only wait, 2 (the
    /// default): the Neural Engine too, if its models are in `tree_pv_gpu_dir` (`MAP.whole.v512.mlmodelc`). With `tree_pv_waves_core` the
    /// Neural Engine reads the boards of the core's half then, and with 3 those of the waves as well.
    pub tree_pv_waves_beside: u32,
    /// With `tree_pv_waves`: the next wave goes down the tree while the last one is worked out (`WaveHow::both`). Off by default.
    pub tree_pv_waves_both: bool,
    /// With `tree_pv_waves`: the core searches too, one line at a time, in a half of the tree of its own that has `tree_pv_flow_nodes`
    /// positions (`victris_gpusearch::joint`). Off by default.
    pub tree_pv_waves_core: bool,
    /// ... and the positions that the waves' tree has room for then.
    pub tree_pv_waves_nodes: u32,
    /// With `tree_pv_waves`: a wave has at most this part of the lines so far (`WaveHow::share`, 0.03 by default).
    pub tree_pv_waves_share: f32,
    /// With `tree_pv_flow`: a small file, the same for all the machine's bots, in which each says when it is on the clock and how
    /// much hangs on its move (`stake`), so that others hold back on the GPU they share (`gpusearch::turns`). A bot that
    /// waits for its next tick while another is on the clock keeps to `tree_pv_flow_turns_wait`, batches out and lines waiting ([1, 512]);
    /// one that is on the clock itself keeps to `tree_pv_flow_turns_less` ([2, 1024]) while `tree_pv_flow_turns_by` (40) more hangs on another's
    /// move. Alone, or with nothing more at stake elsewhere, it has its own settings. "", the default: nobody holds back.
    pub tree_pv_flow_turns: String,
    pub tree_pv_flow_turns_wait: [u32; 2],
    pub tree_pv_flow_turns_less: [u32; 2],
    pub tree_pv_flow_turns_by: u16,
    /// With `tree_pv_flow`: batches out at once (1 to 4), and whether the GPU may work on two of them
    /// side by side. Which is fastest depends on the machine, and a wrong one costs more than half
    /// of the lines: `cargo run --release -p victris-gpusearch --example speed` tells them apart.
    pub tree_pv_flow_out: u32,
    pub tree_pv_flow_side: bool,
    /// With `tree_pv_flow`: what comes after a new position is worked out ahead only where so many
    /// more lines can be expected before the search ends (0, the default: everywhere). About 1 saves
    /// a sixth of the GPU's work for the same lines.
    pub tree_pv_flow_least: f32,
    /// With `tree_pv_flow`: how many of the likely next positions are worked out ahead of each new one, before any line asks
    /// for them (1, the default; 0 to 6). About half of them are never used, which costs lines where the GPU is the limit and
    /// saves the lines a wait where the core is.
    pub tree_pv_flow_ahead: u32,
    /// With `tree_pv_flow`: from so many lines on a position's turns are worth what is known after each of the other fighter's answers, as often as
    /// that one gives them, and not what their own lines brought (`Flow::weighing`). Lines that want to go where there is no room stop, so a turn whose good
    /// answers have none looks better than it is. 0, the default: off. 250: on.
    pub tree_pv_flow_weigh: u32,
    /// With `tree_pv_flow`: a batch waits until so many positions want to go, or no line can go down any more (`Flow::fewest`). A MacBook Air without a fan makes a
    /// quarter more lines a move with 512, where it had 4,000 batches a move of 95 to 200 positions. 0, the default: it goes as soon as there is one and a place is free.
    pub tree_pv_flow_few: u32,
    /// With `tree_pv_flow` and no waves: so many whole trees side by side (`victris_gpusearch::many`), for a bot that has a Mac to itself: one tree keeps one fast core
    /// busy and most of the GPU idle. The lines of the root's turns are added up at the end; guesses at an opponent out of sight are dealt out to the trees. Every tree
    /// has a store of `tree_pv_flow_nodes`, `tree_pv_flow_out` batches out and `tree_pv_flow_waiting` lines waiting; `tree_pv_flow_lines` counts for all together. With
    /// `tree_pv_flow_engine` the last tree has the Neural Engine and the others the GPU. 1, the default: one tree. At most 4.
    pub tree_pv_flow_trees: u32,
    /// With `tree_pv_flow_trees`: how much harder or softer than the first each tree is pulled by the network's shares (`many::pulls`: 0.1 gives 1, 0.9, 1.1 and 0.8 times
    /// as hard), so that they don't all go the same way. 0: the same for all. 0.1, the default.
    pub tree_pv_flow_trees_apart: f32,
    /// With `tree_pv_flow_trees`: so many times in a move the trees tell each other what they found at the positions near the root, so that all choose their turns there by
    /// the lines of all (`victris_gpusearch::tops`). 0, the default: never, their lines are only added up at the end. 24: about every 20 ms.
    pub tree_pv_flow_trees_tell: u32,
    /// With `tree_pv_flow` and no waves: the Neural Engine runs the network, and the GPU only works out the positions and their lists of turns. Its models
    /// `MAP.whole.v512.mlmodelc` lie beside the networks in `tree_pv_gpu_dir` (tools/nine_models.py); where one is missing the GPU does it all, as without this.
    /// Batches take longer there: `tree_pv_flow_out` 3. false, the default: off.
    pub tree_pv_flow_engine: bool,
    /// With `tree_pv_flow`: the search leaves the Mac's fast cores to the bots that don't have this, and so do the Neural Engine's own threads. 1: it gets a fast core
    /// while none of them wants it, and does its lines on a slow one otherwise. 2: slow ones only. What answers the ladder stays as it was. 0, the default: off.
    pub tree_pv_flow_spare: u32,
    /// With `tree_pv_flow_engine`, or with waves and the Neural Engine for the core's half (`tree_pv_waves_beside` 2): so many threads on the Mac's slow cores work
    /// out the positions and their lists of turns, and the GPU has nothing to do with these batches (`victris_gpusearch::cores`). 5 keep three to four slow cores at
    /// work with some 300,000 lines a move. Batches are out up to 4 at a time: `tree_pv_flow_out` 4. 0, the default: the GPU does it.
    pub tree_pv_flow_cores: u32,
    /// How far those threads leave the fast cores to others, as `tree_pv_flow_spare` has it. 2, the default: the slow ones only.
    pub tree_pv_flow_cores_spare: u32,
    /// With `tree_pv_flow`: no more than so many lines from one turn to the next, those in the wait for the next tick too, however fast the machine is. For a bot that
    /// is to leave the GPU to others most of the time. A turn's searches for several guesses share them by their weights. 0, the default: as many as the time allows.
    pub tree_pv_flow_lines: u32,
    /// The GPU, the Neural Engine and the fast cores are shared with the machine's other bots: the router
    /// (`fleet chip`) says how much each search may use, by what the bots see (`crate::chip`).
    /// The bot begins every move with all it can use, and goes on so when no router answers. Read from
    /// the default playbook when the process starts, not match by match.
    pub chip_router: bool,
    /// Fixed search size: stop after this many iterations instead of at `tree_ms` (still never
    /// past the time cap); 0: by time. For self-play: more games an hour, and the same game
    /// every time from the same seed.
    pub tree_iters: u32,
    /// Gate only: this bot's own simulation (tracker and search) uses engine 0.23.0's pickups
    /// (`Rules::legacy_pickups`), as every release before the 0.24.0 port did.
    pub engine_023: bool,
    /// Opening book (part 5): per "<map>/<seat>", the turn to play at a tick when we stand on
    /// the book's tile then (written by `openbook`); off the line, the search decides.
    pub book: std::collections::HashMap<String, Vec<(i32, P, Value)>>,
    pub tree_quiet_buff: u32,
    /// tree search settings, for tuning offline: ticks of quiet play-out at a leaf (6),
    /// the exploration constant (1.5), the share of the prior spread evenly (0.25)
    pub tree_quiet: u32,
    /// searches run side by side on this many threads, their visits added (1 = one search)
    pub tree_threads: u32,
    /// out of sight, each search thread splits its time over this many guesses of where
    /// the opponent stands (needs `tree_fog`)
    pub tree_fog_samples: u32,
    pub tree_c: f64,
    pub tree_even: f64,
    /// weight (hp per unit of log probability) of the learned movement prior: how likely
    /// a strong bot is to hold, step toward, away, sideways or dash in our situation
    /// (`movemodel`, fitted on 922 replay games; it predicts 50% of their moves in unseen
    /// games against 43% for a plain table). 0 = off.
    pub move_prior_weight: f64,
    /// weight (hp per unit of log odds) of the learned attack prior: how likely a strong
    /// bot is to fire, throw the frostburst or use the repulsor in our situation. Added
    /// to that attack's merit; negative when they would hold it. 0 = off.
    pub attack_prior_weight: f64,
    /// search: what a dash costs the opponent in our model of it. We value our own dash
    /// highly (`dash_cost`), but the ladder's best spend theirs freely to dash in and
    /// fire, so their price can be set lower.
    pub their_dash_cost: f64,
    /// how often the opponent's reactive dodge of a shot already in the air succeeds, in
    /// rollouts and plans. 1 = always (the old assumption). Replays of the top twelve put
    /// it near 0.2 for a target whose step was spent when the shot left.
    pub dodge_prob: f64,
    /// the same for a shot that needs a tick more to arrive (negative = use `dodge_prob`).
    /// Replays: a target with its step in hand is hit 43 to 52% of the time by a shot two
    /// ticks out and 18 to 38% by one three ticks out.
    pub dodge_prob_far: f64,
    /// added to a frostburst's merit when the target's dash stays on cooldown until the
    /// burst goes off. Replays: such bursts are worth 11 to 13 hp over ten ticks (the
    /// target is slowed nine times in ten and the next shot lands), all others about 0.
    pub frost_combo: f64,
    /// taken from a frostburst's merit when the target can dash before it goes off: the
    /// price of having it on cooldown when the opening comes.
    pub frost_wait_cost: f64,
    /// with a value above 0, the burst is held (`frost_wait_cost`) only against an
    /// opponent that dashes: one seen dashing in this match, or any opponent before this
    /// tick. Bots that never dash give no opening, and against them the burst is best
    /// thrown at once (scout games: holding wins 89% against 98% under a rating of 2000).
    pub frost_hold_grace: i32,
    /// the price of our dash while we stand in the opponent's frostburst (negative = the
    /// usual `dash_cost`). Replays: the top bots dash out of a burst 70% of the time when
    /// they can and come out 5 hp ahead; we dash out 26% of the time, walk out slowed and
    /// come out 2 ahead. The dash (12 ticks) is back before the next burst (14).
    pub dash_cost_frosted: f64,
    /// how often the opponent dashes out of a hit it cannot step away from, in rollouts
    /// (0 = never, the old assumption). Replays: a shot at a target whose step is spent
    /// and whose dash is ready lands about 60% of the time against 88% with the dash gone.
    pub dash_dodge: f64,
    /// the same for a slowed opponent (two or more ticks from its next step), which
    /// dashes far more often: our shots at such targets land 8 to 36% of the time.
    pub dash_dodge_slowed: f64,
    /// plan search: ticks looked ahead along our own plans against the opponent model
    /// (0 or 1 = off)
    pub plan_depth: u32,
    /// plan search: plans kept at each depth
    pub plan_width: usize,
    /// plan search: only turns within this many hp of the game solve's best are eligible
    pub plan_margin: f64,
    /// plan search: how much the game solve's value still counts when ranking eligible turns
    pub plan_solve_weight: f64,
    /// plan search: cost of each shot inside a plan
    pub plan_fire_cost: f64,
    /// search: weight of the fitted tempo evaluation at the leaves (0 = off)
    pub tempo_weight: f64,
    /// cost of ending a step (so with no step next tick) within `stuck_range` tiles of an
    /// opponent whose shot is ready
    pub stuck_penalty: f64,
    pub stuck_range: i32,
    /// search: on the second tick, give the opponent its repulsor after any movement.
    /// Strong ladder bots slam us the tick after we step, when we cannot move away.
    pub model_slams: bool,
    /// search: how many of the best turns to play out a second tick (0 = one tick only)
    pub deepen: usize,
    /// search: dodge-only ticks played after the second tick
    pub deep_rollout: i32,
    /// search: deepen only when the opponent is within this many tiles
    pub deep_range: i32,
    /// consider dashing to the opponent's side and firing the repulsor in the same tick
    pub dash_slam: bool,
    /// cost of ending on a tile where a step-in or dash-in repulsor would slam us into a wall
    pub slam_risk: f64,
    /// search: include the opponent's repulsor among its options even when its other
    /// attacks are left out (a step in and a shove into a wall is the ladder's staple)
    pub model_repulsor: bool,
}

impl Default for Playbook {
    fn default() -> Self {
        Playbook {
            name: "matrix-5".into(),
            maps: Default::default(),
            fire_cost: 3.0,
            repulsor_cost: 1.0,
            frost_cost: 0.5,
            frost_value: 2.5,
            stun_bonus: 8.0,
            average_weight: 0.15,
            threat_weight: 0.0,
            step_cost_near: 0.3,
            dash_cost: 10.0,
            preferred_distance: 3.5,
            distance_weight: 0.4,
            goal_weight: 0.7,
            health_pad_missing_hp: 10,
            incoming_weight: 1.0,
            step_cost_under_fire: 0.3,
            search: true,
            rollout_ticks: 4,
            model_attacks: false,
            sample: false,
            lead_shots: true,
            model_repulsor: true,
            dash_slam: true,
            slam_risk: 5.0,
            depth: 2,
            deep3_rows: 4,
            inner_rows: 3,
            inner_cols: 3,
            think_ms: 0,
            threads: 1,
            hard_ms: 250,
            dodge_prob: 1.0,
            dodge_prob_far: -1.0,
            frost_combo: 0.0,
            frost_wait_cost: 0.0,
            frost_hold_grace: 0,
            dash_cost_frosted: -1.0,
            dash_dodge: 0.0,
            dash_dodge_slowed: 0.0,
            plan_depth: 0,
            plan_width: 12,
            plan_margin: 2.0,
            plan_solve_weight: 1.0,
            plan_fire_cost: 1.0,
            their_dash_cost: 10.0,
            prior_weight: 0.0,
            prior_hold: 0.5,
            prior_model: false,
            pad_race: false,
            pad_bonus: 0.0,
            tree_ms: 0,
            tree_depth: 12,
            tree_value: 0.0,
            tree_fog: 0,
            tree_gen: 0,
            tree_lead: false,
            tree_slam: false,
            tree_own_priors: false,
            tree_dash_burst: false,
            tree_lead_them: false,
            tree_expand_at: 0,
            tree_max_nodes: 0,
            tree_solve: 0,
            tree_net: 0.0,
            tree_net_hp: 0.0,
            tree_net_value: 0.0,
            tree_net_cap: 0.0,
            tree_depth_buff: 0,
            tree_reuse: false,
            tree_plans: false,
            tree_plan_playout: false,
            tree_win_shape: 0.0,
            tree_slam_value: 0.0,
            tree_loaded_value: 0.0,
            tree_heal_value: 0.0,
            tree_phase_gens: Vec::new(),
            tree_strategy: 0.0,
            tree_strategy_own: false,
            tree_slam_prior: 0.0,
            tree_strategy_w: Vec::new(),
            tree_strategy_prior: 0.0,
            tree_strategy_force: String::new(),
            tree_calib: false,
            tree_deadline_k: 0,
            tree_deadline_ext: 0,
            tree_turn_model: String::new(),
            tree_raw_dir: String::new(),
            tree_pv_dir: String::new(),
            tree_pv_model_dir: String::new(),
            tree_pv_fog: false,
            tree_pv_fog_ticks: 0,
            track_shot_origin: false,
            track_heard_shot: false,
            tree_pv_fog_timers: false,
            track_unseen: false,
            track_healing: false,
            tree_pv_fog_maps: Vec::new(),
            tree_pv_fog_guesses: 3,
            tree_pv_open: false,
            tree_pv_wander: 0.0,
            tree_pv_wander_seed: 0,
            tree_pv_wide: 0.0,
            tree_pv_roam: 0.0,
            tree_pv_roam_seen: false,
            tree_pv_roam_timed: false,
            tree_pv_roam_pads: None,
            tree_pv_roam_reach: 6,
            tree_pv_roam_early: 2,
            tree_pv_snipe: 0.0,
            tree_pv_snipe_gap: 0,
            tree_pv_ponder: 0,
            tree_pv_mix: 0.0,
            tree_pv_mix_gain: victris_engine::mixturn::How::default().gain as f64,
            tree_pv_mix_lines: victris_engine::mixturn::How::default().floor,
            tree_pv_mix_read: victris_engine::mixturn::How::default().read as f64,
            tree_pv_weigh: 0.0,
            tree_pv_trust: 1.0,
            tree_pv_threads: 1,
            tree_pv_lead: 0,
            tree_pv_pull: 0.0,
            tree_pv_rays: 0,
            tree_pv_frosts: 0,
            tree_pv_blind_shots: false,
            tree_pv_blind_theirs: None,
            tree_pv_corner_shots: false,
            tree_pv_corner_theirs: None,
            tree_pv_wall_shots: false,
            tree_pv_unseen_frost: false,
            tree_pv_unseen_lead: false,
            tree_pv_unseen_lanes: false,
            tree_pv_unseen_odds: 0,
            tree_pv_frost_reach: false,
            tree_pv_whole_list: false,
            tree_pv_dodge: false,
            tree_pv_dodge_into: false,
            tree_pv_carry: false,
            sure_push: 0,
            sure_push_dash: false,
            setups: String::new(),
            plan_within: 0.0,
            plan_price: 0.0,
            unseen_price: 0.0,
            unseen_near: 0.0,
            unseen_worth: 0.01,
            unseen_seek: 0.0,
            unseen_still: String::new(),
            unseen_open: String::new(),
            unseen_goals: false,
            seen_open: String::new(),
            take_open: String::new(),
            unseen_fire: 0.0,
            plan_ticks: 3,
            plan_starts: 0.0,
            plan_terms: Vec::new(),
            layers: String::new(),
            layers_ms: 350,
            layers_threads: 1,
            layers_deep: 6,
            setup_value: 0.0,
            setup_share: 0.0,
            tree_pv_corner_maps: Vec::new(),
            tree_pv_known: false,
            tree_pv_blind_spread: false,
            tree_pv_plan: 0,
            tree_pv_plan_places: 6,
            tree_pv_plan_maps: Vec::new(),
            tree_pv_nodes: 400_000,
            tree_pv_gpu_dir: String::new(),
            tree_pv_flight: 512,
            tree_pv_flight_batch: 0,
            tree_pv_flight_out: 2,
            tree_pv_flight_loss: 1.0,
            tree_pv_flight_pairs: false,
            tree_pv_gpu_nodes: 300_000,
            tree_pv_gpu_threads: 1,
            tree_pv_gpu_guess: true,
            tree_pv_flow: false,
            tree_pv_flow_nodes: 1_000_000,
            tree_pv_flow_waiting: 1024,
            tree_pv_flow_join: 0,
            tree_pv_flow_known: 0,
            tree_pv_flow_together: 1,
            tree_pv_flow_heavy: 128,
            tree_pv_flow_armed: 0,
            tree_pv_waves: 0,
            tree_pv_waves_beside: 2,
            tree_pv_waves_both: false,
            tree_pv_waves_core: false,
            tree_pv_waves_nodes: 2_000_000,
            tree_pv_waves_share: 0.03,
            tree_pv_flow_turns: String::new(),
            tree_pv_flow_turns_wait: [1, 512],
            tree_pv_flow_turns_less: [2, 1024],
            tree_pv_flow_turns_by: 40,
            tree_pv_flow_out: 2,
            tree_pv_flow_side: false,
            tree_pv_flow_least: 0.0,
            tree_pv_flow_ahead: 1,
            tree_pv_flow_weigh: 0,
            tree_pv_flow_few: 0,
            tree_pv_flow_trees: 1,
            tree_pv_flow_trees_apart: 0.1,
            tree_pv_flow_trees_tell: 0,
            tree_pv_flow_engine: false,
            tree_pv_flow_spare: 0,
            tree_pv_flow_cores: 0,
            tree_pv_flow_cores_spare: 2,
            tree_pv_flow_lines: 0,
            chip_router: false,
            tree_iters: 0,
            engine_023: false,
            book: std::collections::HashMap::new(),
            tree_quiet_buff: 0,
            tree_quiet: 6,
            tree_threads: 1,
            tree_fog_samples: 1,
            tree_c: 1.5,
            tree_even: 0.25,
            move_prior_weight: 0.0,
            attack_prior_weight: 0.0,
            rollout_punish: false,
            press_bonus: 0.0,
            tempo_weight: 1.0,
            stuck_penalty: 0.0,
            stuck_range: 3,
            model_shots: true,
            model_slams: true,
            deepen: 16,
            deep_rollout: 1,
            deep_range: 6,
        }
    }
}

impl Playbook {
    /// `PvConfig::blind` for a search where we are fighter `me`.
    /// Who has the shots past a corner in a search for fighter `me` on the map `map`.
    pub fn corner_for(&self, me: usize, map: &str) -> [u8; 2] {
        if !self.tree_pv_corner_maps.is_empty() && !self.tree_pv_corner_maps.iter().any(|m| m == map) {
            return [0; 2];
        }
        let level = |on: bool| if on { 1 + self.tree_pv_wall_shots as u8 * (1 + self.tree_pv_unseen_frost as u8) } else { 0 };
        let mut b = [level(self.tree_pv_corner_theirs.unwrap_or(self.tree_pv_corner_shots)); 2];
        b[me] = level(self.tree_pv_corner_shots);
        b
    }

    /// The settings of `tree_pv_flow`.
    pub fn flow_ways(&self) -> crate::gpuflow::Ways {
        let pair = |w: [u32; 2]| (w[0], w[1]);
        let turns = Some(&self.tree_pv_flow_turns).filter(|p| !p.is_empty()).and_then(|p| crate::gpuflow::turns(p));
        let sharing = turns.map(|turns| victris_gpusearch::turns::Sharing { turns, weight: None, waiting: pair(self.tree_pv_flow_turns_wait), less: pair(self.tree_pv_flow_turns_less), by: self.tree_pv_flow_turns_by });
        crate::gpuflow::Ways { nodes: self.tree_pv_flow_nodes, waiting: self.tree_pv_flow_waiting, side: self.tree_pv_flow_side, out: self.tree_pv_flow_out, least: self.tree_pv_flow_least, ahead: self.tree_pv_flow_ahead, join: self.tree_pv_flow_join, known: self.tree_pv_flow_known, together: self.tree_pv_flow_together, heavy: self.tree_pv_flow_heavy, armed: self.tree_pv_flow_armed, waves: self.tree_pv_waves, beside: self.tree_pv_waves_beside, both: self.tree_pv_waves_both, core: self.tree_pv_waves_core, wave_nodes: self.tree_pv_waves_nodes, share: self.tree_pv_waves_share, pull: self.pull(), engine: self.tree_pv_flow_engine, spare: self.tree_pv_flow_spare, cores: self.tree_pv_flow_cores, cores_spare: self.tree_pv_flow_cores_spare, most: self.tree_pv_flow_lines, weigh: self.tree_pv_flow_weigh, fewest: self.tree_pv_flow_few, trees: self.tree_pv_flow_trees, trees_apart: self.tree_pv_flow_trees_apart, trees_tell: self.tree_pv_flow_trees_tell, sharing }
    }
    /// How `tree_pv_mix` weighs the pairs of turns.
    pub fn mix_how(&self) -> victris_engine::mixturn::How {
        victris_engine::mixturn::How { gain: self.tree_pv_mix_gain as f32, read: self.tree_pv_mix_read as f32, floor: self.tree_pv_mix_lines, ..Default::default() }
    }
    /// `tree_pv_pull`, or the search's own.
    pub fn pull(&self) -> f32 {
        if self.tree_pv_pull > 0.0 { self.tree_pv_pull as f32 } else { victris_engine::pvsearch::PvConfig::default().c }
    }

    /// `tree_pv_wide`: the even share at the root of every learned search this playbook runs
    /// (the search's own default when the switch is off).
    pub fn wide_root(&self) -> f32 {
        if self.tree_pv_wide > 0.0 {
            self.tree_pv_wide as f32
        } else {
            victris_engine::pvsearch::PvConfig::default().even_root
        }
    }

    pub fn blind_for(&self, me: usize) -> [bool; 2] {
        let mut b = [self.tree_pv_blind_theirs.unwrap_or(self.tree_pv_blind_shots); 2];
        b[me] = self.tree_pv_blind_shots;
        b
    }

    /// The settings for a match on `map`: these, or with the map's own laid over them.
    pub fn on_map(&self, map: &str) -> Playbook {
        self.maps.get(map).map_or_else(|| self.clone(), |v| Playbook::from_json(&self.name, v))
    }

    /// The default playbook with any fields in `v` replaced.
    pub fn from_json(name: &str, v: &Value) -> Playbook {
        let mut p = Playbook { name: name.to_string(), ..Playbook::default() };
        for (map, over) in v.get("maps").and_then(Value::as_object).into_iter().flatten() {
            let (Some(all), Some(over)) = (v.as_object(), over.as_object()) else { continue };
            let mut all = all.clone();
            all.remove("maps");
            all.extend(over.clone());
            p.maps.insert(map.clone(), Value::Object(all));
        }
        // "book": {"<map>/<seat>": {"book": [{"tick", "pos", "turn"}, ...]} or [...] }
        if let Some(books) = v.get("book").and_then(Value::as_object) {
            for (key, b) in books {
                let list = b.get("book").unwrap_or(b);
                let line: Vec<(i32, P, Value)> = list
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .filter_map(|x| {
                                let tick = x.get("tick")?.as_i64()? as i32;
                                let pos = x.get("pos")?.as_array()?;
                                Some((tick, [pos.first()?.as_i64()? as i32, pos.get(1)?.as_i64()? as i32], x.get("turn")?.clone()))
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                p.book.insert(key.clone(), line);
            }
        }
        let f = |k: &str, slot: &mut f64| {
            if let Some(x) = v.get(k).and_then(Value::as_f64) {
                *slot = x;
            }
        };
        f("fire_cost", &mut p.fire_cost);
        f("repulsor_cost", &mut p.repulsor_cost);
        f("frost_cost", &mut p.frost_cost);
        f("frost_value", &mut p.frost_value);
        f("stun_bonus", &mut p.stun_bonus);
        f("average_weight", &mut p.average_weight);
        f("threat_weight", &mut p.threat_weight);
        f("step_cost_near", &mut p.step_cost_near);
        f("dash_cost", &mut p.dash_cost);
        f("preferred_distance", &mut p.preferred_distance);
        f("distance_weight", &mut p.distance_weight);
        f("goal_weight", &mut p.goal_weight);
        f("incoming_weight", &mut p.incoming_weight);
        f("step_cost_under_fire", &mut p.step_cost_under_fire);
        f("slam_risk", &mut p.slam_risk);
        f("stuck_penalty", &mut p.stuck_penalty);
        f("tempo_weight", &mut p.tempo_weight);
        f("press_bonus", &mut p.press_bonus);
        f("prior_weight", &mut p.prior_weight);
        f("their_dash_cost", &mut p.their_dash_cost);
        f("dodge_prob", &mut p.dodge_prob);
        f("dodge_prob_far", &mut p.dodge_prob_far);
        f("frost_combo", &mut p.frost_combo);
        f("frost_wait_cost", &mut p.frost_wait_cost);
        f("move_prior_weight", &mut p.move_prior_weight);
        f("tree_value", &mut p.tree_value);
        f("tree_c", &mut p.tree_c);
        f("tree_net", &mut p.tree_net);
        f("tree_net_hp", &mut p.tree_net_hp);
        f("tree_net_value", &mut p.tree_net_value);
        f("tree_net_cap", &mut p.tree_net_cap);
        f("tree_win_shape", &mut p.tree_win_shape);
        f("tree_slam_value", &mut p.tree_slam_value);
        f("tree_loaded_value", &mut p.tree_loaded_value);
        f("tree_heal_value", &mut p.tree_heal_value);
        f("tree_strategy", &mut p.tree_strategy);
        f("tree_slam_prior", &mut p.tree_slam_prior);
        f("tree_strategy_prior", &mut p.tree_strategy_prior);
        if let Some(m) = v.get("tree_strategy_force").and_then(Value::as_str) {
            p.tree_strategy_force = m.to_string();
        }
        if let Some(a) = v.get("tree_strategy_w").and_then(Value::as_array) {
            p.tree_strategy_w = a.iter().filter_map(Value::as_f64).collect();
        }
        if let Some(a) = v.get("tree_phase_gens").and_then(Value::as_array) {
            p.tree_phase_gens = a.iter().filter_map(|x| x.as_u64().map(|n| n as usize)).collect();
        }
        f("tree_even", &mut p.tree_even);
        f("pad_bonus", &mut p.pad_bonus);
        f("attack_prior_weight", &mut p.attack_prior_weight);
        f("dash_cost_frosted", &mut p.dash_cost_frosted);
        f("dash_dodge", &mut p.dash_dodge);
        f("dash_dodge_slowed", &mut p.dash_dodge_slowed);
        f("plan_margin", &mut p.plan_margin);
        f("plan_solve_weight", &mut p.plan_solve_weight);
        f("plan_fire_cost", &mut p.plan_fire_cost);
        if let Some(x) = v.get("plan_depth").and_then(Value::as_u64) {
            p.plan_depth = x as u32;
        }
        if let Some(x) = v.get("plan_width").and_then(Value::as_u64) {
            p.plan_width = x as usize;
        }
        f("prior_hold", &mut p.prior_hold);
        let u = |k: &str| v.get(k).and_then(Value::as_u64);
        if let Some(x) = u("depth") {
            p.depth = x as u32;
        }
        if let Some(x) = u("deep3_rows") {
            p.deep3_rows = x as usize;
        }
        if let Some(x) = u("inner_rows") {
            p.inner_rows = x as usize;
        }
        if let Some(x) = u("inner_cols") {
            p.inner_cols = x as usize;
        }
        if let Some(x) = u("think_ms") {
            p.think_ms = x;
        }
        if let Some(x) = u("threads") {
            p.threads = x as usize;
        }
        if let Some(x) = u("hard_ms") {
            p.hard_ms = x;
        }
        if let Some(x) = v.get("stuck_range").and_then(Value::as_i64) {
            p.stuck_range = x as i32;
        }
        if let Some(x) = v.get("health_pad_missing_hp").and_then(Value::as_i64) {
            p.health_pad_missing_hp = x as i32;
        }
        if let Some(x) = v.get("search").and_then(Value::as_bool) {
            p.search = x;
        }
        for (key, slot) in [("model_attacks", &mut p.model_attacks), ("sample", &mut p.sample), ("lead_shots", &mut p.lead_shots), ("model_repulsor", &mut p.model_repulsor), ("dash_slam", &mut p.dash_slam), ("model_shots", &mut p.model_shots), ("model_slams", &mut p.model_slams), ("rollout_punish", &mut p.rollout_punish), ("prior_model", &mut p.prior_model), ("pad_race", &mut p.pad_race), ("tree_lead", &mut p.tree_lead), ("tree_slam", &mut p.tree_slam), ("tree_own_priors", &mut p.tree_own_priors), ("tree_dash_burst", &mut p.tree_dash_burst), ("tree_lead_them", &mut p.tree_lead_them), ("tree_reuse", &mut p.tree_reuse), ("tree_plans", &mut p.tree_plans), ("tree_plan_playout", &mut p.tree_plan_playout), ("tree_strategy_own", &mut p.tree_strategy_own), ("tree_calib", &mut p.tree_calib)] {
            if let Some(x) = v.get(key).and_then(Value::as_bool) {
                *slot = x;
            }
        }
        if let Some(x) = v.get("tree_ms").and_then(Value::as_u64) {
            p.tree_ms = x;
        }
        if let Some(x) = v.get("tree_fog").and_then(Value::as_i64) {
            p.tree_fog = x as i32;
        }
        if let Some(x) = v.get("tree_depth_buff").and_then(Value::as_u64) {
            p.tree_depth_buff = x as u32;
        }
        if let Some(x) = v.get("tree_iters").and_then(Value::as_u64) {
            p.tree_iters = x as u32;
        }
        if let Some(x) = v.get("engine_023").and_then(Value::as_bool) {
            p.engine_023 = x;
        }
        if let Some(x) = v.get("tree_raw_dir").and_then(Value::as_str) {
            p.tree_raw_dir = x.to_string();
        }
        if let Some(x) = v.get("tree_pv_dir").and_then(Value::as_str) {
            p.tree_pv_dir = x.to_string();
        }
        if let Some(x) = v.get("tree_pv_model_dir").and_then(Value::as_str) {
            p.tree_pv_model_dir = x.to_string();
        }
        if let Some(x) = v.get("tree_pv_fog").and_then(Value::as_bool) {
            p.tree_pv_fog = x;
        }
        if let Some(a) = v.get("tree_pv_fog_maps").and_then(Value::as_array) {
            p.tree_pv_fog_maps = a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect();
        }
        if let Some(x) = v.get("track_unseen").and_then(Value::as_bool) {
            p.track_unseen = x;
        }
        if let Some(x) = v.get("track_healing").and_then(Value::as_bool) {
            p.track_healing = x;
        }
        if let Some(x) = v.get("tree_pv_fog_timers").and_then(Value::as_bool) {
            p.tree_pv_fog_timers = x;
        }
        if let Some(x) = v.get("track_shot_origin").and_then(Value::as_bool) {
            p.track_shot_origin = x;
        }
        if let Some(x) = v.get("track_heard_shot").and_then(Value::as_bool) {
            p.track_heard_shot = x;
        }
        if let Some(x) = v.get("tree_pv_fog_ticks").and_then(Value::as_u64) {
            p.tree_pv_fog_ticks = x as u32;
        }
        if let Some(x) = v.get("tree_pv_fog_guesses").and_then(Value::as_u64) {
            p.tree_pv_fog_guesses = (x as u32).clamp(1, 8);
        }
        if let Some(x) = v.get("tree_pv_open").and_then(Value::as_bool) {
            p.tree_pv_open = x;
        }
        if let Some(x) = v.get("tree_pv_wander").and_then(Value::as_f64) {
            p.tree_pv_wander = x.clamp(0.0, 1.0);
        }
        if let Some(x) = v.get("tree_pv_wide").and_then(Value::as_f64) {
            p.tree_pv_wide = x.clamp(0.0, 1.0);
        }
        if let Some(x) = v.get("tree_pv_roam").and_then(Value::as_f64) {
            p.tree_pv_roam = x.clamp(0.0, 1.0);
        }
        if let Some(x) = v.get("tree_pv_roam_seen").and_then(Value::as_bool) {
            p.tree_pv_roam_seen = x;
        }
        if let Some(x) = v.get("tree_pv_roam_timed").and_then(Value::as_bool) {
            p.tree_pv_roam_timed = x;
        }
        if let Some(x) = v.get("tree_pv_roam_reach").and_then(Value::as_i64) {
            p.tree_pv_roam_reach = x.clamp(1, 40) as i32;
        }
        if let Some(x) = v.get("tree_pv_snipe").and_then(Value::as_f64) {
            p.tree_pv_snipe = x.clamp(0.0, 1.0);
        }
        if let Some(x) = v.get("tree_pv_snipe_gap").and_then(Value::as_i64) {
            p.tree_pv_snipe_gap = x.clamp(0, 8) as i32;
        }
        if let Some(x) = v.get("tree_pv_roam_early").and_then(Value::as_i64) {
            p.tree_pv_roam_early = x.clamp(0, 40) as i32;
        }
        if let Some(x) = v.get("tree_pv_roam_pads").and_then(Value::as_str) {
            p.tree_pv_roam_pads = match x {
                "health" => Some(PadKind::Health),
                "power" => Some(PadKind::Power),
                _ => None,
            };
        }
        if let Some(x) = v.get("tree_pv_wander_seed").and_then(Value::as_u64) {
            p.tree_pv_wander_seed = x;
        }
        if let Some(x) = v.get("tree_pv_ponder").and_then(Value::as_u64) {
            p.tree_pv_ponder = x as u32;
        }
        if let Some(x) = v.get("tree_pv_mix").and_then(Value::as_f64) {
            p.tree_pv_mix = x.clamp(0.0, 0.5);
        }
        if let Some(x) = v.get("tree_pv_mix_gain").and_then(Value::as_f64) {
            p.tree_pv_mix_gain = x.clamp(0.0, 2.0);
        }
        if let Some(x) = v.get("tree_pv_mix_lines").and_then(Value::as_u64) {
            p.tree_pv_mix_lines = x.clamp(1, 100_000) as u32;
        }
        if let Some(x) = v.get("tree_pv_mix_read").and_then(Value::as_f64) {
            p.tree_pv_mix_read = x.clamp(0.0, 1.0);
        }
        if let Some(x) = v.get("tree_pv_weigh").and_then(Value::as_f64) {
            p.tree_pv_weigh = x.clamp(0.0, 0.5);
        }
        if let Some(x) = v.get("tree_pv_trust").and_then(Value::as_f64) {
            p.tree_pv_trust = x.clamp(0.0, 1.0);
        }
        if let Some(x) = v.get("tree_pv_threads").and_then(Value::as_u64) {
            p.tree_pv_threads = (x as u32).clamp(1, 16);
        }
        if let Some(x) = v.get("tree_pv_lead").and_then(Value::as_u64) {
            p.tree_pv_lead = x as u32;
        }
        if let Some(x) = v.get("tree_pv_pull").and_then(Value::as_f64) {
            p.tree_pv_pull = x;
        }
        if let Some(x) = v.get("tree_pv_rays").and_then(Value::as_u64) {
            p.tree_pv_rays = x as u32;
        }
        if let Some(x) = v.get("tree_pv_frosts").and_then(Value::as_u64) {
            p.tree_pv_frosts = x as u32;
        }
        if let Some(x) = v.get("tree_pv_blind_shots").and_then(Value::as_bool) {
            p.tree_pv_blind_shots = x;
        }
        if let Some(x) = v.get("tree_pv_corner_shots").and_then(Value::as_bool) {
            p.tree_pv_corner_shots = x;
        }
        if let Some(x) = v.get("tree_pv_corner_theirs").and_then(Value::as_bool) {
            p.tree_pv_corner_theirs = Some(x);
        }
        if let Some(x) = v.get("tree_pv_wall_shots").and_then(Value::as_bool) {
            p.tree_pv_wall_shots = x;
        }
        if let Some(x) = v.get("tree_pv_unseen_frost").and_then(Value::as_bool) {
            p.tree_pv_unseen_frost = x;
        }
        if let Some(x) = v.get("tree_pv_unseen_lanes").and_then(Value::as_bool) {
            p.tree_pv_unseen_lanes = x;
        }
        if let Some(x) = v.get("tree_pv_frost_reach").and_then(Value::as_bool) {
            p.tree_pv_frost_reach = x;
        }
        if let Some(x) = v.get("tree_pv_whole_list").and_then(Value::as_bool) {
            p.tree_pv_whole_list = x;
        }
        if let Some(x) = v.get("tree_pv_dodge").and_then(Value::as_bool) {
            p.tree_pv_dodge = x;
        }
        if let Some(x) = v.get("tree_pv_dodge_into").and_then(Value::as_bool) {
            p.tree_pv_dodge_into = x;
        }
        if let Some(x) = v.get("tree_pv_unseen_odds").and_then(Value::as_u64) {
            p.tree_pv_unseen_odds = x as u32;
        }
        if let Some(x) = v.get("tree_pv_unseen_lead").and_then(Value::as_bool) {
            p.tree_pv_unseen_lead = x;
        }
        if let Some(x) = v.get("tree_pv_carry").and_then(Value::as_bool) {
            p.tree_pv_carry = x;
        }
        if let Some(x) = v.get("sure_push_dash").and_then(Value::as_bool) {
            p.sure_push_dash = x;
        }
        if let Some(x) = v.get("setups").and_then(Value::as_str) {
            p.setups = x.to_string();
        }
        if let Some(x) = v.get("setup_value").and_then(Value::as_f64) {
            p.setup_value = x.clamp(0.0, 1.0);
        }
        if let Some(x) = v.get("setup_share").and_then(Value::as_f64) {
            p.setup_share = x.clamp(0.0, 1.0);
        }
        if let Some(x) = v.get("layers").and_then(Value::as_str) {
            p.layers = x.to_string();
        }
        if let Some(x) = v.get("layers_ms").and_then(Value::as_u64) {
            p.layers_ms = x.clamp(10, 10_000) as u32;
        }
        if let Some(x) = v.get("layers_threads").and_then(Value::as_u64) {
            p.layers_threads = x.clamp(1, 16) as usize;
        }
        if let Some(x) = v.get("layers_deep").and_then(Value::as_u64) {
            p.layers_deep = x.clamp(1, 14) as usize;
        }
        if let Some(x) = v.get("plan_within").and_then(Value::as_f64) {
            p.plan_within = x.clamp(0.0, 1000.0);
        }
        if let Some(x) = v.get("plan_ticks").and_then(Value::as_u64) {
            p.plan_ticks = x.clamp(1, 5) as usize;
        }
        if let Some(x) = v.get("plan_starts").and_then(Value::as_f64) {
            p.plan_starts = x.max(0.0);
        }
        if let Some(a) = v.get("plan_terms").and_then(Value::as_array) {
            p.plan_terms = a.iter().filter_map(Value::as_f64).collect();
        }
        if let Some(x) = v.get("unseen_price").and_then(Value::as_f64) {
            p.unseen_price = x.clamp(0.0, 1.0);
        }
        if let Some(x) = v.get("unseen_worth").and_then(Value::as_f64) {
            p.unseen_worth = x.max(0.0);
        }
        if let Some(x) = v.get("unseen_near").and_then(Value::as_f64) {
            p.unseen_near = x.clamp(0.0, 1.0);
        }
        if let Some(x) = v.get("unseen_still").and_then(Value::as_str) {
            p.unseen_still = x.to_string();
        }
        if let Some(x) = v.get("unseen_open").and_then(Value::as_str) {
            p.unseen_open = x.to_string();
        }
        if let Some(x) = v.get("unseen_goals").and_then(Value::as_bool) {
            p.unseen_goals = x;
        }
        if let Some(x) = v.get("take_open").and_then(Value::as_str) {
            p.take_open = x.to_string();
        }
        if let Some(x) = v.get("seen_open").and_then(Value::as_str) {
            p.seen_open = x.to_string();
        }
        if let Some(x) = v.get("unseen_seek").and_then(Value::as_f64) {
            p.unseen_seek = x.clamp(0.0, 4.0);
        }
        if let Some(x) = v.get("unseen_fire").and_then(Value::as_f64) {
            p.unseen_fire = x.clamp(0.0, 1.0);
        }
        if let Some(x) = v.get("plan_price").and_then(Value::as_f64) {
            p.plan_price = x.clamp(0.0, 1.0);
        }
        if let Some(x) = v.get("sure_push").and_then(Value::as_i64) {
            p.sure_push = x as i32;
        }
        if let Some(a) = v.get("tree_pv_corner_maps").and_then(Value::as_array) {
            p.tree_pv_corner_maps = a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect();
        }
        if let Some(x) = v.get("tree_pv_known").and_then(Value::as_bool) {
            p.tree_pv_known = x;
        }
        if let Some(x) = v.get("tree_pv_blind_theirs").and_then(Value::as_bool) {
            p.tree_pv_blind_theirs = Some(x);
        }
        if let Some(x) = v.get("tree_pv_blind_spread").and_then(Value::as_bool) {
            p.tree_pv_blind_spread = x;
        }
        if let Some(x) = v.get("tree_pv_plan").and_then(Value::as_u64) {
            p.tree_pv_plan = x as u32;
        }
        if let Some(x) = v.get("tree_pv_plan_places").and_then(Value::as_u64) {
            p.tree_pv_plan_places = (x as u32).clamp(1, 16);
        }
        if let Some(a) = v.get("tree_pv_plan_maps").and_then(Value::as_array) {
            p.tree_pv_plan_maps = a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect();
        }
        if let Some(x) = v.get("tree_pv_nodes").and_then(Value::as_u64) {
            p.tree_pv_nodes = (x as u32).clamp(1_000, 4_000_000);
        }
        if let Some(x) = v.get("tree_pv_gpu_dir").and_then(Value::as_str) {
            p.tree_pv_gpu_dir = x.to_string();
        }
        if let Some(x) = v.get("tree_pv_flight_loss").and_then(Value::as_f64) {
            p.tree_pv_flight_loss = x.clamp(0.0, 1.0);
        }
        if let Some(x) = v.get("tree_pv_flight_pairs").and_then(Value::as_bool) {
            p.tree_pv_flight_pairs = x;
        }
        if let Some(x) = v.get("tree_pv_flight").and_then(Value::as_u64) {
            p.tree_pv_flight = (x as u32).clamp(16, 1024);
        }
        if let Some(x) = v.get("tree_pv_flight_batch").and_then(Value::as_u64) {
            p.tree_pv_flight_batch = x.min(256) as u32;
        }
        if let Some(x) = v.get("tree_pv_flight_out").and_then(Value::as_u64) {
            p.tree_pv_flight_out = x.clamp(1, 6) as u32;
        }
        if let Some(x) = v.get("tree_pv_gpu_nodes").and_then(Value::as_u64) {
            p.tree_pv_gpu_nodes = (x as u32).clamp(10_000, 4_000_000);
        }
        if let Some(x) = v.get("tree_pv_gpu_threads").and_then(Value::as_u64) {
            p.tree_pv_gpu_threads = (x as u32).clamp(1, 4);
        }
        if let Some(x) = v.get("tree_pv_flow").and_then(Value::as_bool) {
            p.tree_pv_flow = x;
        }
        if let Some(x) = v.get("tree_pv_flow_nodes").and_then(Value::as_u64) {
            p.tree_pv_flow_nodes = (x as u32).clamp(10_000, 6_000_000);
        }
        if let Some(x) = v.get("tree_pv_flow_join").and_then(Value::as_u64) {
            p.tree_pv_flow_join = x.min(2) as u32;
        }
        if let Some(x) = v.get("tree_pv_flow_known").and_then(Value::as_u64) {
            p.tree_pv_flow_known = if x == 0 { 0 } else { (x.min(1 << 21) as u32).next_power_of_two() };
        }
        if let Some(x) = v.get("tree_pv_flow_together").and_then(Value::as_u64) {
            p.tree_pv_flow_together = x.clamp(1, 32) as u32;
        }
        if let Some(x) = v.get("tree_pv_flow_heavy").and_then(Value::as_u64) {
            p.tree_pv_flow_heavy = x.clamp(1, 1 << 20) as u32;
        }
        if let Some(x) = v.get("tree_pv_flow_armed").and_then(Value::as_u64) {
            p.tree_pv_flow_armed = x.min(24) as u32;
        }
        if let Some(x) = v.get("tree_pv_waves").and_then(Value::as_u64) {
            p.tree_pv_waves = x.min(victris_gpusearch::wave::WIDEST as u64) as u32;
        }
        if let Some(x) = v.get("tree_pv_waves_beside").and_then(Value::as_u64) {
            p.tree_pv_waves_beside = x.min(3) as u32;
        }
        if let Some(x) = v.get("tree_pv_waves_both").and_then(Value::as_bool) {
            p.tree_pv_waves_both = x;
        }
        if let Some(x) = v.get("tree_pv_waves_core").and_then(Value::as_bool) {
            p.tree_pv_waves_core = x;
        }
        if let Some(x) = v.get("tree_pv_waves_nodes").and_then(Value::as_u64) {
            p.tree_pv_waves_nodes = x.clamp(100_000, 4_000_000) as u32;
        }
        if let Some(x) = v.get("tree_pv_waves_share").and_then(Value::as_f64) {
            p.tree_pv_waves_share = (x as f32).clamp(0.002, 0.25);
        }
        if let Some(x) = v.get("tree_pv_flow_turns").and_then(Value::as_str) {
            p.tree_pv_flow_turns = x.to_string();
        }
        // batches out and lines waiting
        let pair = |k: &str, to: &mut [u32; 2]| {
            if let Some([out, lines]) = v.get(k).and_then(Value::as_array).and_then(|a| Some([a.first()?.as_u64()?, a.get(1)?.as_u64()?])) {
                *to = [out.clamp(1, 4) as u32, lines.clamp(16, crate::gpuflow::MOST as u64) as u32];
            }
        };
        pair("tree_pv_flow_turns_wait", &mut p.tree_pv_flow_turns_wait);
        pair("tree_pv_flow_turns_less", &mut p.tree_pv_flow_turns_less);
        if let Some(x) = v.get("tree_pv_flow_turns_by").and_then(Value::as_u64) {
            p.tree_pv_flow_turns_by = x.min(1000) as u16;
        }
        if let Some(x) = v.get("tree_pv_flow_waiting").and_then(Value::as_u64) {
            p.tree_pv_flow_waiting = x.clamp(16, crate::gpuflow::MOST as u64) as u32;
        }
        if let Some(x) = v.get("tree_pv_flow_out").and_then(Value::as_u64) {
            p.tree_pv_flow_out = x.clamp(1, 4) as u32;
        }
        if let Some(x) = v.get("tree_pv_flow_side").and_then(Value::as_bool) {
            p.tree_pv_flow_side = x;
        }
        if let Some(x) = v.get("tree_pv_flow_least").and_then(Value::as_f64) {
            p.tree_pv_flow_least = (x as f32).clamp(0.0, 100.0);
        }
        if let Some(x) = v.get("tree_pv_flow_ahead").and_then(Value::as_u64) {
            p.tree_pv_flow_ahead = x.min(6) as u32;
        }
        if let Some(x) = v.get("tree_pv_flow_weigh").and_then(Value::as_u64) {
            p.tree_pv_flow_weigh = x.min(1 << 20) as u32;
        }
        if let Some(x) = v.get("tree_pv_flow_few").and_then(Value::as_u64) {
            p.tree_pv_flow_few = x.min(1024) as u32;
        }
        if let Some(x) = v.get("tree_pv_flow_trees").and_then(Value::as_u64) {
            p.tree_pv_flow_trees = x.clamp(1, 4) as u32;
        }
        if let Some(x) = v.get("tree_pv_flow_trees_tell").and_then(Value::as_u64) {
            p.tree_pv_flow_trees_tell = x.min(100) as u32;
        }
        if let Some(x) = v.get("tree_pv_flow_trees_apart").and_then(Value::as_f64) {
            p.tree_pv_flow_trees_apart = (x as f32).clamp(0.0, 0.3);
        }
        if let Some(x) = v.get("tree_pv_flow_engine").and_then(Value::as_bool) {
            p.tree_pv_flow_engine = x;
        }
        if let Some(x) = v.get("tree_pv_flow_spare").and_then(Value::as_u64) {
            p.tree_pv_flow_spare = x.min(2) as u32;
        }
        if let Some(x) = v.get("tree_pv_flow_cores").and_then(Value::as_u64) {
            p.tree_pv_flow_cores = x.min(16) as u32;
        }
        if let Some(x) = v.get("tree_pv_flow_cores_spare").and_then(Value::as_u64) {
            p.tree_pv_flow_cores_spare = x.min(2) as u32;
        }
        if let Some(x) = v.get("tree_pv_flow_lines").and_then(Value::as_u64) {
            p.tree_pv_flow_lines = x.min(1 << 30) as u32;
        }
        if let Some(x) = v.get("tree_pv_gpu_guess").and_then(Value::as_bool) {
            p.tree_pv_gpu_guess = x;
        }
        if let Some(x) = v.get("chip_router").and_then(Value::as_bool) {
            p.chip_router = x;
        }
        if let Some(x) = v.get("tree_turn_model").and_then(Value::as_str) {
            p.tree_turn_model = x.to_string();
        }
        if let Some(x) = v.get("tree_deadline_ext").and_then(Value::as_u64) {
            p.tree_deadline_ext = x as u32;
        }
        if let Some(x) = v.get("tree_deadline_k").and_then(Value::as_u64) {
            p.tree_deadline_k = x as u32;
        }
        if let Some(x) = v.get("tree_quiet_buff").and_then(Value::as_u64) {
            p.tree_quiet_buff = x as u32;
        }
        if let Some(x) = v.get("tree_solve").and_then(Value::as_u64) {
            p.tree_solve = x as u32;
        }
        if let Some(x) = v.get("tree_max_nodes").and_then(Value::as_u64) {
            p.tree_max_nodes = x as u32;
        }
        if let Some(x) = v.get("tree_expand_at").and_then(Value::as_u64) {
            p.tree_expand_at = x as u32;
        }
        if let Some(x) = v.get("tree_fog_samples").and_then(Value::as_u64) {
            p.tree_fog_samples = x as u32;
        }
        if let Some(x) = v.get("tree_threads").and_then(Value::as_u64) {
            p.tree_threads = x as u32;
        }
        if let Some(x) = v.get("tree_quiet").and_then(Value::as_u64) {
            p.tree_quiet = x as u32;
        }
        if let Some(x) = v.get("tree_gen").and_then(Value::as_u64) {
            p.tree_gen = x as u32;
        }
        if let Some(x) = v.get("tree_depth").and_then(Value::as_u64) {
            p.tree_depth = x as u32;
        }
        if let Some(x) = v.get("frost_hold_grace").and_then(Value::as_i64) {
            p.frost_hold_grace = x as i32;
        }
        if let Some(x) = v.get("rollout_ticks").and_then(Value::as_i64) {
            p.rollout_ticks = x as i32;
        }
        if let Some(x) = v.get("deepen").and_then(Value::as_i64) {
            p.deepen = x.max(0) as usize;
        }
        if let Some(x) = v.get("deep_rollout").and_then(Value::as_i64) {
            p.deep_rollout = x as i32;
        }
        if let Some(x) = v.get("deep_range").and_then(Value::as_i64) {
            p.deep_range = x as i32;
        }
        p
    }
}

pub struct Decision {
    pub turn: RawTurn,
    /// engine ticks simulated to reach it
    pub sims: u32,
    pub score: f64,
    /// short label of why, for the log
    pub note: &'static str,
}

/// Walking distance from every tile to `goal` (8 directions, the engine's corner rule).
fn distances(e: &Engine, goal: P) -> Vec<i32> {
    let (w, h) = (e.map.w, e.map.h);
    let mut dist = vec![i32::MAX; (w * h) as usize];
    if e.map.is_wall(goal) {
        return dist;
    }
    let mut q = VecDeque::new();
    dist[(goal[1] * w + goal[0]) as usize] = 0;
    q.push_back(goal);
    while let Some(p) = q.pop_front() {
        let d = dist[(p[1] * w + p[0]) as usize];
        for dir in 0..8u8 {
            // Walking is symmetric under the corner rule, so searching outward from the goal is fine.
            if e.map.step_blocked(p, dir) {
                continue;
            }
            let n = add(p, DIR_VEC[dir as usize]);
            let i = (n[1] * w + n[0]) as usize;
            if dist[i] == i32::MAX {
                dist[i] = d + 1;
                q.push_back(n);
            }
        }
    }
    dist
}

/// The learned priors: models of how the ladder's strong bots move and attack, fitted
/// from replays (`victris_engine::models`).
mod movemodel {
    use victris_engine::geom::{chebyshev, P};
    use victris_engine::models;
    use victris_engine::movefeat::{features, N};
    use victris_engine::state::State;
    use victris_engine::Engine;

    pub fn feats(e: &Engine, s: &State, x: usize) -> [f32; N] {
        features(e, s, x)
    }

    /// Probabilities of hold, toward, away, sideways, dash.
    pub fn probs(f: &[f32; N]) -> [f32; 5] {
        models::move_probs(f)
    }

    /// Log odds that a strong bot uses the attack here: 0 shot, 1 frostburst, 2 repulsor.
    pub fn attack_log_odds(f: &[f32; N], which: usize) -> f64 {
        let w = match which {
            0 => &models::SHOT_WEIGHTS,
            1 => &models::FROST_WEIGHTS,
            _ => &models::BURST_WEIGHTS,
        };
        let p = models::yes_prob(w, f).clamp(0.02, 0.98) as f64;
        (p / (1.0 - p)).ln()
    }

    /// The class of one of our candidate moves (`kind`: 0 stay, 1 step, 2 dash).
    pub fn class(kind: u8, from: P, dest: P, enemy: P) -> usize {
        match kind {
            0 => 0,
            2 => 4,
            _ => {
                let (before, after) = (chebyshev(from, enemy), chebyshev(dest, enemy));
                if after < before { 1 } else if after > before { 2 } else { 3 }
            }
        }
    }
}

/// The measured opponent: how the ladder's strong bots act in a given tempo situation.
mod oppmodel {
    use super::Kit;
    use victris_engine::geom::{add, chebyshev, DIR_VEC};
    use victris_engine::rules::AttackKind;
    use victris_engine::state::Fighter;
    use victris_engine::turn::{AttackIn, DirIn, RawTurn, TargetIn};
    use victris_engine::Engine;

    // Generated by `oppstats --emit` from 922 replay games of the three top owners' bots, house-mbot and house-champion.
    // [step toward, step away, step sideways, dash | dash ready, shot, frostburst | ready, repulsor | ready within 2]
    pub const TABLE: [[f32; 7]; 24] = [
        [0.267, 0.225, 0.135, 0.037, 0.000, 0.169, 0.324], // 1-2 tiles | own shot away  | their shot away  | step ready
        [0.000, 0.000, 0.000, 0.192, 0.000, 0.274, 0.243], // 1-2 tiles | own shot away  | their shot away  | step spent
        [0.168, 0.303, 0.204, 0.055, 0.000, 0.179, 0.396], // 1-2 tiles | own shot away  | their shot ready | step ready
        [0.000, 0.000, 0.000, 0.426, 0.000, 0.257, 0.294], // 1-2 tiles | own shot away  | their shot ready | step spent
        [0.262, 0.177, 0.133, 0.022, 0.541, 0.095, 0.176], // 1-2 tiles | own shot ready | their shot away  | step ready
        [0.000, 0.000, 0.000, 0.157, 0.619, 0.091, 0.124], // 1-2 tiles | own shot ready | their shot away  | step spent
        [0.174, 0.309, 0.259, 0.036, 0.569, 0.075, 0.267], // 1-2 tiles | own shot ready | their shot ready | step ready
        [0.000, 0.000, 0.000, 0.320, 0.624, 0.095, 0.207], // 1-2 tiles | own shot ready | their shot ready | step spent
        [0.346, 0.201, 0.161, 0.074, 0.000, 0.186, 0.000], // 3-4 tiles | own shot away  | their shot away  | step ready
        [0.000, 0.000, 0.000, 0.195, 0.000, 0.247, 0.000], // 3-4 tiles | own shot away  | their shot away  | step spent
        [0.157, 0.248, 0.176, 0.076, 0.000, 0.140, 0.000], // 3-4 tiles | own shot away  | their shot ready | step ready
        [0.000, 0.000, 0.000, 0.171, 0.000, 0.238, 0.000], // 3-4 tiles | own shot away  | their shot ready | step spent
        [0.470, 0.113, 0.137, 0.068, 0.271, 0.080, 0.000], // 3-4 tiles | own shot ready | their shot away  | step ready
        [0.000, 0.000, 0.000, 0.236, 0.185, 0.133, 0.000], // 3-4 tiles | own shot ready | their shot away  | step spent
        [0.189, 0.091, 0.119, 0.046, 0.172, 0.040, 0.000], // 3-4 tiles | own shot ready | their shot ready | step ready
        [0.000, 0.000, 0.000, 0.141, 0.203, 0.148, 0.000], // 3-4 tiles | own shot ready | their shot ready | step spent
        [0.571, 0.175, 0.101, 0.043, 0.000, 0.197, 0.000], // 5-6 tiles | own shot away  | their shot away  | step ready
        [0.000, 0.000, 0.000, 0.076, 0.000, 0.312, 0.000], // 5-6 tiles | own shot away  | their shot away  | step spent
        [0.374, 0.204, 0.116, 0.081, 0.000, 0.153, 0.000], // 5-6 tiles | own shot away  | their shot ready | step ready
        [0.000, 0.000, 0.000, 0.074, 0.000, 0.261, 0.000], // 5-6 tiles | own shot away  | their shot ready | step spent
        [0.580, 0.164, 0.088, 0.056, 0.202, 0.162, 0.000], // 5-6 tiles | own shot ready | their shot away  | step ready
        [0.000, 0.000, 0.000, 0.172, 0.314, 0.211, 0.000], // 5-6 tiles | own shot ready | their shot away  | step spent
        [0.372, 0.134, 0.086, 0.089, 0.249, 0.136, 0.000], // 5-6 tiles | own shot ready | their shot ready | step ready
        [0.000, 0.000, 0.000, 0.078, 0.339, 0.251, 0.000], // 5-6 tiles | own shot ready | their shot ready | step spent
    ];

    /// A probability for each of the opponent's columns (its candidate turns), from the
    /// table row of its situation: range, whose shot is ready, whether it can step.
    /// A movement class's share is split evenly over the columns in it; attacks are
    /// taken as independent of movement. Sums to 1.
    pub fn prior(e: &Engine, columns: &[RawTurn], en: &Fighter, my: &Fighter, k: &Kit) -> Vec<f64> {
        let d = chebyshev(en.pos, my.pos);
        let band = if d <= 2 { 0 } else if d <= 4 { 1 } else { 2 };
        let ready = |f: &Fighter| k.ranged.map(|a| f.cd_attack[a as usize] == 0).unwrap_or(false);
        let idx = band * 8 + (ready(en) as usize) * 4 + (ready(my) as usize) * 2 + (en.cd_move != 0) as usize;
        let row = TABLE[idx];
        // 0 hold, 1 toward, 2 away, 3 sideways, 4 dash
        let class = |t: &RawTurn| -> usize {
            if matches!(t.dash, DirIn::Dir(_)) {
                4
            } else if let DirIn::Dir(dir) = t.mv {
                let after = chebyshev(add(en.pos, DIR_VEC[dir as usize]), my.pos);
                if after < d { 1 } else if after > d { 2 } else { 3 }
            } else {
                0
            }
        };
        let mut count = [0usize; 5];
        for t in columns {
            if t.attack == AttackIn::None {
                count[class(t)] += 1;
            }
        }
        let mut share = [0.0f64, row[0] as f64, row[1] as f64, row[2] as f64, row[3] as f64];
        for c in 1..5 {
            if count[c] == 0 {
                share[c] = 0.0;
            }
        }
        share[0] = (1.0 - share[1..].iter().sum::<f64>()).max(0.02);
        let (p_shot, p_burst) = (row[4] as f64, row[6] as f64);
        let mut out: Vec<f64> = columns
            .iter()
            .map(|t| {
                let c = class(t);
                let n = count[c].max(1) as f64;
                let attack = match t.attack {
                    AttackIn::None => {
                        let has = |want: u8| {
                            columns.iter().any(|o| o.mv == t.mv && o.dash == t.dash && matches!(o.attack, AttackIn::Named { attack, .. } if attack == want))
                        };
                        let mut none = 1.0;
                        if k.ranged.map(has).unwrap_or(false) {
                            none -= p_shot;
                        }
                        if k.repulsor.map(has).unwrap_or(false) {
                            none -= p_burst;
                        }
                        none.max(0.0)
                    }
                    AttackIn::Named { attack, target } => match e.rules.attacks[attack as usize].kind {
                        // only the shot at where we stand; a shot led at another tile is the solver's business
                        AttackKind::Projectile { .. } if target == TargetIn::Tile(my.pos) => p_shot,
                        AttackKind::Burst { .. } => p_burst,
                        _ => 0.0,
                    },
                    AttackIn::Unknown => 0.0,
                };
                share[c] / n * attack
            })
            .collect();
        let total: f64 = out.iter().sum();
        if total > 0.0 {
            out.iter_mut().for_each(|p| *p /= total);
        }
        out
    }
}

struct Kit {
    ranged: Option<u8>,
    frost: Option<(u8, i32)>,
    repulsor: Option<u8>,
}

fn kit(e: &Engine) -> Kit {
    let mut k = Kit { ranged: None, frost: None, repulsor: None };
    for (i, a) in e.rules.attacks.iter().enumerate() {
        match a.kind {
            AttackKind::Projectile { .. } if k.ranged.is_none() => k.ranged = Some(i as u8),
            AttackKind::Area { range, .. } if k.frost.is_none() => k.frost = Some((i as u8, range)),
            AttackKind::Burst { .. } if k.repulsor.is_none() => k.repulsor = Some(i as u8),
            _ => {}
        }
    }
    k
}

/// One simulated tick's outcome for us: positive is good.
fn outcome(e: &Engine, before: &State, me: usize, turns: &[RawTurn; 2], pb: &Playbook, sims: &mut u32) -> f64 {
    let mut s = *before;
    e.step(&mut s, turns);
    *sims += 1;
    let (my0, en0) = (before.fighters[me], before.fighters[1 - me]);
    let mut v = (en0.hp - s.fighters[1 - me].hp) as f64 - (my0.hp - s.fighters[me].hp) as f64;
    if s.fighters[1 - me].state == FState::Stunned && en0.state != FState::Stunned {
        v += pb.stun_bonus;
    }
    if s.fighters[me].state == FState::Stunned && my0.state != FState::Stunned {
        v -= pb.stun_bonus;
    }
    if !s.fighters[1 - me].alive {
        v += 1000.0;
    }
    if !s.fighters[me].alive {
        v -= 1000.0;
    }
    // While the opponent cannot act, our shots already in the air land for sure: count them.
    let mut k = 0;
    while s.result.is_none() && k < 3 && s.fighters[1 - me].state != FState::Idle {
        let hp = s.fighters[1 - me].hp;
        e.step(&mut s, &[RawTurn::IDLE, RawTurn::IDLE]);
        *sims += 1;
        v += (hp - s.fighters[1 - me].hp) as f64;
        if !s.fighters[1 - me].alive {
            v += 1000.0;
        }
        k += 1;
    }
    v
}

/// One cell of the matrix game: both turns played on the exact engine, then a few ticks
/// in which each side only steps out of what would hit it. The value is hp taken from
/// the opponent minus hp lost, with a bonus for stuns and a large one for a kill.
fn tick_value(e: &Engine, before: &State, me: usize, turns: &[RawTurn; 2], pb: &Playbook, rollout: i32, leaf: bool, sims: &mut u32) -> (f64, State) {
    let mut s = *before;
    e.step(&mut s, turns);
    *sims += 1;
    let after_tick = s;
    let (my0, en0) = (before.fighters[me], before.fighters[1 - me]);
    let mut v = 0.0;
    if s.fighters[1 - me].state == FState::Stunned && en0.state != FState::Stunned {
        v += pb.stun_bonus;
    }
    if s.fighters[me].state == FState::Stunned && my0.state != FState::Stunned {
        v -= pb.stun_bonus;
    }
    for r in 0..rollout {
        if s.result.is_some() {
            break;
        }
        let base = s;
        // What each side does unprompted: nothing, or with the punish policy the free
        // hit when the other cannot move.
        let mut plan = [RawTurn::IDLE, RawTurn::IDLE];
        if pb.rollout_punish {
            plan = [quick_turn(e, &base, 0), quick_turn(e, &base, 1)];
        }
        let sum = e.step(&mut s, &plan);
        *sims += 1;
        if sum.hp_lost == [0, 0] {
            continue;
        }
        // Someone would be hit: whoever can still step, and was not already moving,
        // looks for a way out (keeping any attack it had planned).
        let mut dodge = plan;
        let mut any = false;
        let mut dashed = 0.0; // the chance the opponent really dashes out, when the model lets it
        for x in 0..2 {
            let f = &base.fighters[x];
            if sum.hp_lost[x] == 0 || f.state != FState::Idle || plan[x].mv != victris_engine::turn::DirIn::None {
                continue;
            }
            let mut stepped = false;
            if f.cd_move == 0 {
                for d in 0..8u8 {
                    if e.map.step_blocked(f.pos, d) {
                        continue;
                    }
                    let mut trial = base;
                    let mut t2 = dodge;
                    t2[x].mv = victris_engine::turn::DirIn::Dir(d);
                    let r = e.step(&mut trial, &t2);
                    *sims += 1;
                    if r.hp_lost[x] == 0 {
                        dodge[x].mv = victris_engine::turn::DirIn::Dir(d);
                        any = true;
                        stepped = true;
                        break;
                    }
                }
            }
            // No step saves it. The opponent may spend its dash instead, and a slowed one
            // usually does.
            let p = if f.cd_move >= 2 { pb.dash_dodge_slowed } else { pb.dash_dodge };
            if !stepped && x != me && p > 0.0 && f.cd_dash == 0 && plan[x].dash == victris_engine::turn::DirIn::None {
                for d in 0..8u8 {
                    let mut trial = base;
                    let mut t2 = dodge;
                    t2[x].dash = victris_engine::turn::DirIn::Dir(d);
                    let r = e.step(&mut trial, &t2);
                    *sims += 1;
                    if r.hp_lost[x] == 0 {
                        dodge[x].dash = victris_engine::turn::DirIn::Dir(d);
                        any = true;
                        dashed = p;
                        break;
                    }
                }
            }
        }
        if any {
            // A reactive dodge is not certain. Replays show a target whose step was spent
            // when the shot left still gets hit about four times in five, so the damage
            // the opponent side-stepped here is credited at the rate it really lands.
            if dodge[1 - me].mv != plan[1 - me].mv {
                let p = if r > 0 && pb.dodge_prob_far >= 0.0 { pb.dodge_prob_far } else { pb.dodge_prob };
                v += (1.0 - p) * sum.hp_lost[1 - me] as f64;
            }
            if dashed > 0.0 {
                v += (1.0 - dashed) * sum.hp_lost[1 - me] as f64;
            }
            s = base;
            e.step(&mut s, &dodge);
            *sims += 1;
        }
    }
    v += (en0.hp - s.fighters[1 - me].hp) as f64 - (my0.hp - s.fighters[me].hp) as f64;
    if !s.fighters[1 - me].alive {
        v += 1000.0;
    }
    if !s.fighters[me].alive {
        v -= 1000.0;
    }
    // At a leaf, add what the position is worth beyond the ticks played: the fitted
    // tempo value of the state right after the searched tick.
    if leaf && pb.tempo_weight != 0.0 && after_tick.result.is_none() {
        v += pb.tempo_weight * victris_engine::tempo::value(e, &after_tick, me, &victris_engine::tempo::WEIGHTS) as f64;
    }
    (v, after_tick)
}

/// The turn a fighter takes in a rollout under the punish policy: the hit that cannot
/// be avoided, if there is one, and otherwise nothing (it keeps its step in hand).
/// Cheap by design: a few comparisons, no simulation.
fn quick_turn(e: &Engine, s: &State, x: usize) -> RawTurn {
    let (f, o) = (&s.fighters[x], &s.fighters[1 - x]);
    if f.state != FState::Idle || !o.alive {
        return RawTurn::IDLE;
    }
    let d = chebyshev(f.pos, o.pos);
    let stuck = o.state != FState::Idle || o.cd_move > 0;
    if !stuck || d > 3 {
        return RawTurn::IDLE;
    }
    let mut shot = None;
    let mut burst = None;
    for (i, a) in e.rules.attacks.iter().enumerate() {
        if f.cd_attack[i] != 0 {
            continue;
        }
        match a.kind {
            AttackKind::Projectile { .. } if shot.is_none() => shot = Some(i as u8),
            AttackKind::Burst { push } if burst.is_none() => burst = Some((i as u8, push)),
            _ => {}
        }
    }
    // Next to a fighter that cannot move, with a wall behind it: the slam.
    if let Some((a, push)) = burst {
        if d == 1 && !o.invulnerable {
            if let Some(dir) = octant(f.pos, o.pos) {
                let mut p = o.pos;
                for _ in 0..push {
                    if e.map.step_blocked(p, dir) {
                        return RawTurn::IDLE.with_burst(a);
                    }
                    p = add(p, DIR_VEC[dir as usize]);
                }
            }
        }
    }
    if let Some(a) = shot {
        if !e.map.has_line_of_sight(f.pos, o.pos) {
            return RawTurn::IDLE;
        }
        // Within two tiles the shot lands this tick; from three, step in and fire.
        if d <= 2 {
            return RawTurn::IDLE.with_attack(a, o.pos);
        }
        if f.cd_move == 0 {
            let want = [(o.pos[0] - f.pos[0]).signum(), (o.pos[1] - f.pos[1]).signum()];
            if let Some(dir) = (0..8u8).find(|i| DIR_VEC[*i as usize] == want) {
                if !e.map.step_blocked(f.pos, dir) {
                    return RawTurn::step(dir).with_attack(a, o.pos);
                }
            }
        }
    }
    RawTurn::IDLE
}

/// The opponent as the plan search imagines it: it takes the hit we cannot avoid, walks
/// out of our frostburst while it can, steps out of anything else about to hit it, and
/// otherwise keeps its step in hand. Simple on purpose; the plan search is only trusted
/// among turns the game solve already rates as safe.
fn model_turn(e: &Engine, s: &State, x: usize, avoided: &mut i32, sims: &mut u32) -> RawTurn {
    *avoided = 0;
    let mut t = quick_turn(e, s, x);
    let f = &s.fighters[x];
    if f.state != FState::Idle || f.cd_move != 0 || t.mv != victris_engine::turn::DirIn::None {
        return t;
    }
    // Standing in the opponent's area: leave by the shortest way out.
    let inside = |p: P| s.areas().iter().any(|b| b.owner as usize != x && e.map.in_blast(b.pos, b.radius, p));
    if inside(f.pos) {
        let mut best: Option<(i32, u8)> = None;
        for d in 0..8u8 {
            if e.map.step_blocked(f.pos, d) {
                continue;
            }
            let q = add(f.pos, DIR_VEC[d as usize]);
            if q == s.fighters[1 - x].pos {
                continue;
            }
            let score = if inside(q) { 1 } else { 0 };
            if best.map(|(b, _)| score < b).unwrap_or(true) {
                best = Some((score, d));
            }
        }
        if let Some((_, d)) = best {
            t.mv = victris_engine::turn::DirIn::Dir(d);
            return t;
        }
    }
    // About to be hit by something in flight: step aside if a step avoids it.
    let turns = |mine: RawTurn| if x == 0 { [mine, RawTurn::IDLE] } else { [RawTurn::IDLE, mine] };
    let mut probe = *s;
    let would_lose = e.step(&mut probe, &turns(t)).hp_lost[x];
    let hit = would_lose > 0;
    *sims += 1;
    if hit {
        for d in 0..8u8 {
            if e.map.step_blocked(f.pos, d) {
                continue;
            }
            let mut trial = *s;
            let mut alt = t;
            alt.mv = victris_engine::turn::DirIn::Dir(d);
            let lost = e.step(&mut trial, &turns(alt)).hp_lost[x];
            *sims += 1;
            if lost == 0 {
                *avoided = would_lose;
                return alt;
            }
        }
    }
    t
}

/// Our options at a node of the plan search: stay or step, alone or with the attack that
/// fits. Dashes are left out: they are for emergencies, which the game solve handles.
fn plan_options(e: &Engine, s: &State, me: usize, k: &Kit, pb: &Playbook, out: &mut Vec<(RawTurn, f64)>) {
    out.clear();
    let (f, o) = (&s.fighters[me], &s.fighters[1 - me]);
    if f.state != FState::Idle {
        out.push((RawTurn::IDLE, 0.0));
        return;
    }
    let shot = k.ranged.filter(|a| f.cd_attack[*a as usize] == 0);
    let burst = k.repulsor.filter(|a| f.cd_attack[*a as usize] == 0);
    let frost = k.frost.filter(|(a, _)| f.cd_attack[*a as usize] == 0);
    let add_move = |mv: RawTurn, dest: P, out: &mut Vec<(RawTurn, f64)>| {
        out.push((mv, 0.0));
        let d = chebyshev(dest, o.pos);
        if let Some(a) = shot {
            if d <= 4 {
                out.push((mv.with_attack(a, o.pos), pb.plan_fire_cost));
            }
        }
        if let Some(a) = burst {
            if d <= 1 {
                out.push((mv.with_burst(a), pb.repulsor_cost));
            }
        }
    };
    add_move(RawTurn::IDLE, f.pos, out);
    if let Some((a, range)) = frost {
        let d = chebyshev(f.pos, o.pos);
        if d >= 2 && d <= range && can_see(&e.rules, &e.map, f.pos, o.pos) {
            out.push((RawTurn::IDLE.with_attack(a, o.pos), pb.frost_cost));
        }
    }
    if f.cd_move == 0 {
        for d in 0..8u8 {
            if e.map.step_blocked(f.pos, d) {
                continue;
            }
            let dest = add(f.pos, DIR_VEC[d as usize]);
            if dest != o.pos {
                add_move(RawTurn::step(d), dest, out);
            }
        }
    }
}

/// The plan search: after our first turn (and the opponent's modelled reply), a beam
/// search over our next turns against the opponent model, `plan_depth` ticks deep.
/// Returns the best total found: hp taken minus hp lost, a kill bonus, and the tempo
/// value where the plan ends. This is where lines that take several ticks to pay off,
/// such as a frostburst that forces a step and sets up the sure shot, get their value.
fn plan_value(e: &Engine, s: &State, me: usize, first: RawTurn, pb: &Playbook, k: &Kit, sims: &mut u32) -> f64 {
    let turns = |mine: RawTurn, theirs: RawTurn| if me == 0 { [mine, theirs] } else { [theirs, mine] };
    let (my0, en0) = (s.fighters[me].hp, s.fighters[1 - me].hp);
    let score = |st: &State, cost: f64| -> f64 {
        let mut v = (en0 - st.fighters[1 - me].hp) as f64 - (my0 - st.fighters[me].hp) as f64 - cost;
        if !st.fighters[1 - me].alive {
            v += 1000.0;
        }
        if !st.fighters[me].alive {
            v -= 1000.0;
        }
        if st.result.is_none() && pb.tempo_weight != 0.0 {
            v += pb.tempo_weight * victris_engine::tempo::value(e, st, me, &victris_engine::tempo::WEIGHTS) as f64;
        }
        v
    };
    let mut first_state = *s;
    let mut avoided = 0;
    let reply = model_turn(e, s, 1 - me, &mut avoided, sims);
    e.step(&mut first_state, &turns(first, reply));
    *sims += 1;
    // Damage the modelled opponent side-stepped counts at the rate such dodges fail (a negative cost).
    let credit = -(1.0 - pb.dodge_prob) * avoided as f64;
    let mut beam: Vec<(f64, f64, State)> = vec![(score(&first_state, credit), credit, first_state)]; // (score, cost so far, state)
    let mut best = beam[0].0;
    let mut options: Vec<(RawTurn, f64)> = Vec::with_capacity(32);
    let mut next: Vec<(f64, f64, State)> = Vec::with_capacity(512);
    for _ in 1..pb.plan_depth {
        next.clear();
        for (_, cost, st) in &beam {
            if st.result.is_some() {
                next.push((score(st, *cost), *cost, *st));
                continue;
            }
            let mut avoided = 0;
            let reply = model_turn(e, st, 1 - me, &mut avoided, sims);
            let credit = -(1.0 - pb.dodge_prob) * avoided as f64;
            plan_options(e, st, me, k, pb, &mut options);
            for (mine, c) in &options {
                let mut child = *st;
                e.step(&mut child, &turns(*mine, reply));
                *sims += 1;
                let total = cost + c + credit;
                next.push((score(&child, total), total, child));
            }
        }
        if next.is_empty() {
            break;
        }
        next.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
        next.truncate(pb.plan_width.max(1));
        std::mem::swap(&mut beam, &mut next);
        best = beam[0].0;
    }
    best
}

fn cell_value(e: &Engine, before: &State, me: usize, turns: &[RawTurn; 2], pb: &Playbook, sims: &mut u32) -> f64 {
    tick_value(e, before, me, turns, pb, pb.rollout_ticks, true, sims).0
}

/// Where a dash from `from` in `dir` would stop, ignoring anything that moves meanwhile.
fn dash_end(e: &Engine, s: &State, mover: usize, dir: u8) -> P {
    let mut p = s.fighters[mover].pos;
    let other = s.fighters[1 - mover].pos;
    for _ in 0..e.rules.dash_distance {
        if e.map.step_blocked(p, dir) {
            break;
        }
        let n = add(p, DIR_VEC[dir as usize]);
        if n == other {
            break;
        }
        p = n;
    }
    p
}

/// The value for `me` of the tick that starts in `s`, with both sides choosing: our
/// movements with or without a shot or a repulsor, against the opponent's movements.
/// This is the second tick of the deepened search, so it keeps to the turns that decide
/// exchanges and leaves positional merits to the first tick.
fn subgame_value(e: &Engine, s: &State, me: usize, pb: &Playbook, k: &Kit, depth: u32, deadline: Option<Instant>, sims: &mut u32) -> f64 {
    let turns = |mine: RawTurn, theirs: RawTurn| if me == 0 { [mine, theirs] } else { [theirs, mine] };
    let (my, en) = (s.fighters[me], s.fighters[1 - me]);
    let mut mine: Vec<(RawTurn, f64)> = Vec::with_capacity(52);
    if my.state != FState::Idle {
        mine.push((RawTurn::IDLE, 0.0));
    } else {
        let shot = k.ranged.filter(|a| my.cd_attack[*a as usize] == 0);
        let burst = k.repulsor.filter(|a| my.cd_attack[*a as usize] == 0);
        let add_with = |mv: RawTurn, dest: P, cost: f64, mine: &mut Vec<(RawTurn, f64)>| {
            mine.push((mv, cost));
            if let Some(a) = shot {
                mine.push((mv.with_attack(a, en.pos), cost + pb.fire_cost));
            }
            if let Some(a) = burst {
                if chebyshev(dest, en.pos) <= 2 {
                    mine.push((mv.with_burst(a), cost + pb.repulsor_cost));
                }
            }
        };
        add_with(RawTurn::IDLE, my.pos, 0.0, &mut mine);
        for d in 0..8u8 {
            if my.cd_move == 0 && !e.map.step_blocked(my.pos, d) {
                let dest = add(my.pos, DIR_VEC[d as usize]);
                if dest != en.pos {
                    add_with(RawTurn::step(d), dest, 0.0, &mut mine);
                }
            }
            if my.cd_dash == 0 {
                let dest = dash_end(e, s, me, d);
                if dest != my.pos {
                    add_with(RawTurn::dash(d), dest, pb.dash_cost, &mut mine);
                }
            }
        }
    }
    let mut theirs: Vec<(RawTurn, f64)> = vec![(RawTurn::IDLE, 0.0)];
    if en.state == FState::Idle {
        for d in 0..8u8 {
            if en.cd_move == 0 && !e.map.step_blocked(en.pos, d) {
                theirs.push((RawTurn::step(d), 0.0));
            }
            if en.cd_dash == 0 {
                theirs.push((RawTurn::dash(d), pb.their_dash_cost));
            }
        }
        let plain = theirs.len();
        if pb.model_shots {
            if let Some(a) = k.ranged.filter(|a| en.cd_attack[*a as usize] == 0) {
                for i in 0..plain {
                    let (mv, cost) = theirs[i];
                    theirs.push((mv.with_attack(a, my.pos), cost + pb.fire_cost));
                }
            }
        }
        if pb.model_slams && chebyshev(en.pos, my.pos) <= 2 + e.rules.dash_distance {
            if let Some(a) = k.repulsor.filter(|a| en.cd_attack[*a as usize] == 0) {
                for i in 0..plain {
                    let (mv, cost) = theirs[i];
                    theirs.push((mv.with_burst(a), cost + pb.repulsor_cost));
                }
            }
        }
    }
    let (rows, cols) = (mine.len(), theirs.len());
    let mut payoff = vec![0.0f64; rows * cols];
    for (m, (mt, cost)) in mine.iter().enumerate() {
        for (c, (tt, their_cost)) in theirs.iter().enumerate() {
            payoff[m * cols + c] = tick_value(e, s, me, &turns(*mt, *tt), pb, pb.deep_rollout, true, sims).0 - cost + their_cost;
        }
    }
    let (mix_r, mix_c, value) = solve_matrix(&payoff, rows, cols, 60);
    if depth <= 1 || deadline.map(|d| Instant::now() >= d).unwrap_or(false) {
        return value;
    }
    // One tick further for the cells both sides are most likely to reach.
    let top = |mix: &[f64], n: usize| -> Vec<usize> {
        let mut order: Vec<usize> = (0..mix.len()).collect();
        order.sort_by(|a, b| mix[*b].partial_cmp(&mix[*a]).unwrap());
        order.truncate(n);
        order
    };
    for &m in &top(&mix_r, pb.inner_rows) {
        for &c in &top(&mix_c, pb.inner_cols) {
            let (v1, s1) = tick_value(e, s, me, &turns(mine[m].0, theirs[c].0), pb, 0, false, sims);
            let later = if s1.result.is_none() { subgame_value(e, &s1, me, pb, k, depth - 1, deadline, sims) } else { 0.0 };
            payoff[m * cols + c] = v1 + later - mine[m].1 + theirs[c].1;
        }
    }
    solve_matrix(&payoff, rows, cols, 60).2
}

/// Solves a zero-sum matrix game by regret matching. `a[m * cols + e]` is the row
/// player's payoff. Returns both players' average strategies and the game's value.
fn solve_matrix(a: &[f64], rows: usize, cols: usize, iters: usize) -> (Vec<f64>, Vec<f64>, f64) {
    let mut rr = vec![0.0f64; rows];
    let mut rc = vec![0.0f64; cols];
    let mut avg_r = vec![0.0f64; rows];
    let mut avg_c = vec![0.0f64; cols];
    let mut sr = vec![0.0f64; rows];
    let mut sc = vec![0.0f64; cols];
    let mut ur = vec![0.0f64; rows];
    let mut uc = vec![0.0f64; cols];
    let strategy = |regret: &[f64], out: &mut [f64]| {
        let total: f64 = regret.iter().sum();
        if total > 0.0 {
            for (o, r) in out.iter_mut().zip(regret) {
                *o = r / total;
            }
        } else {
            out.fill(1.0 / regret.len() as f64);
        }
    };
    for it in 0..iters {
        strategy(&rr, &mut sr);
        strategy(&rc, &mut sc);
        ur.fill(0.0);
        uc.fill(0.0);
        for m in 0..rows {
            let row = &a[m * cols..(m + 1) * cols];
            let mut u = 0.0;
            for e in 0..cols {
                u += sc[e] * row[e];
                uc[e] += sr[m] * row[e];
            }
            ur[m] = u;
        }
        let v: f64 = sr.iter().zip(&ur).map(|(p, u)| p * u).sum();
        let w = (it + 1) as f64; // later iterations count for more
        for m in 0..rows {
            rr[m] = (rr[m] + ur[m] - v).max(0.0);
            avg_r[m] += w * sr[m];
        }
        for e in 0..cols {
            rc[e] = (rc[e] + v - uc[e]).max(0.0);
            avg_c[e] += w * sc[e];
        }
    }
    let tr: f64 = avg_r.iter().sum();
    let tc: f64 = avg_c.iter().sum();
    avg_r.iter_mut().for_each(|x| *x /= tr);
    avg_c.iter_mut().for_each(|x| *x /= tc);
    let mut value = 0.0;
    for m in 0..rows {
        for e in 0..cols {
            value += avg_r[m] * avg_c[e] * a[m * cols + e];
        }
    }
    (avg_r, avg_c, value)
}

/// ARENA_VISITS=file: for every tree decision with the opponent in view, one line with what
/// the search spent its visits on at the root (shares of hold / toward / away / sideways /
/// dash, then of the turns with a shot, a frostburst and a repulsor) and the 52 move features,
/// as targets for training the move model on the search's own visit counts (`movefit --visits`).
fn dump_visits(e: &victris_engine::Engine, s: &State, me: usize, acts: &[(RawTurn, u32, f64)]) {
    let Some(path) = std::env::var_os("ARENA_VISITS") else { return };
    let (f, o) = (&s.fighters[me], &s.fighters[1 - me]);
    if f.state != FState::Idle || !can_see(&e.rules, &e.map, f.pos, o.pos) {
        return;
    }
    let total: u32 = acts.iter().map(|a| a.1).sum();
    if total == 0 {
        return;
    }
    let mut mv = [0.0f64; 5];
    let mut atk = [0.0f64; 3];
    for (turn, n, _) in acts {
        let w = *n as f64 / total as f64;
        mv[victris_engine::movefeat::move_class(s, me, turn)] += w;
        if let victris_engine::turn::AttackIn::Named { attack, .. } = turn.attack {
            let k = match e.rules.attacks[attack as usize].kind {
                AttackKind::Projectile { .. } => 0,
                AttackKind::Area { .. } => 1,
                AttackKind::Burst { .. } => 2,
            };
            atk[k] += w;
        }
    }
    let feat = victris_engine::movefeat::features(e, s, me);
    let mut line = String::from("V");
    for v in mv.iter().chain(atk.iter()) {
        line.push_str(&format!(" {v:.4}"));
    }
    for v in feat.iter() {
        line.push_str(&format!(" {v:.3}"));
    }
    line.push('\n');
    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = std::io::Write::write_all(&mut file, line.as_bytes());
    }
}

/// A search tree kept between ticks, per match (seed) and seat.
struct Kept {
    tick: i32,
    root: State,
    ours: RawTurn,
    tree: victris_engine::mcts::Tree,
}

thread_local! {
    static KEPT: std::cell::RefCell<std::collections::HashMap<(i64, usize), Kept>> = std::cell::RefCell::new(std::collections::HashMap::new());
}

/// What the router is told as a search begins (`crate::chip`). `root` is our turns with
/// their visits, when the search goes on in last tick's tree.
fn chip_need(t: &Tracker, s: &State, visible: bool, pb: &Playbook, left_ms: u64, root: &[(RawTurn, u32, f32)]) -> fleet::chip::Need {
    let (mine, theirs) = (&s.fighters[t.me], &s.fighters[1 - t.me]);
    let (mut best, mut second, mut all) = (0u32, 0u32, 0u32);
    for (_, n, _) in root {
        all += n;
        if *n > best {
            (best, second) = (*n, best);
        } else if *n > second {
            second = *n;
        }
    }
    fleet::chip::Need {
        tick: s.tick as i64,
        seen: visible,
        away: visible.then(|| chebyshev(mine.pos, theirs.pos) as i64),
        lost: t.enemy_last_seen.map(|(tick, _)| (s.tick - tick) as i64),
        hp: Some([mine.hp as i64, theirs.hp as i64]),
        // (a tree of a few hundred lines says little about which moves are close)
        gap: (all >= 1000).then(|| (best - second) as f64 / all as f64),
        asked_ms: pb.tree_ms as f64,
        cap_ms: left_ms as f64,
        have: all as u64,
    }
}

/// The most cores a search on the GPU takes; `crate::gpu::CORES` may hold it to fewer at any time.
fn gpu_cores(pb: &Playbook) -> usize {
    pb.tree_pv_gpu_threads.max(1) as usize
}

/// How the playbook's searches on the GPU run, with `flight` lines under way.
fn gpu_batching(pb: &Playbook, flight: usize) -> victris_engine::pvsearch::Batching<'static> {
    let least = match pb.tree_pv_flight_batch as usize {
        0 => flight / 4,
        batch => (batch * flight / pb.tree_pv_flight.max(1) as usize).max(1),
    };
    victris_engine::pvsearch::Batching { flight, least, deep: pb.tree_pv_flight_out.max(1) as usize, loss: pb.tree_pv_flight_loss as f32, by_pair: pb.tree_pv_flight_pairs, again: pb.tree_pv_flight_pairs, cap: if pb.tree_pv_flight_pairs { 1.0 } else { 0.0 }, cores: Some(&crate::gpu::CORES), ..Default::default() }
}

/// The learned search's tree kept between ticks, per match (seed) and seat.
struct PvKept {
    tick: i32,
    root: State,
    /// the turn we sent from `root`
    ours: RawTurn,
    /// searched with the big network of `tree_pv_gpu_dir` (the two networks' values do not mix)
    big: bool,
    tree: victris_engine::pvsearch::Tree,
}

/// What `PvKept` is for a tree that stays in a store of `gpuflow` (`tree_pv_flow`).
struct PvFlown {
    tick: i32,
    root: State,
    ours: RawTurn,
    stamp: u64,
    /// the opponent's turns at the root with their lines, for `pv_guess_decide`: they outlast the tree
    theirs: Vec<(RawTurn, u32)>,
}

/// Whether the playbook's searches run by `gpuflow`.
fn flow_on(pb: &Playbook) -> bool {
    pb.tree_pv_flow && !pb.tree_pv_gpu_dir.is_empty() && !pb.tree_pv_known && pb.tree_pv_model_dir.is_empty() && pb.tree_pv_weigh <= 0.0
}

/// One guess at the hidden opponent (`tree_pv_fog_ticks`): the position as it would be with the
/// opponent there, how likely the guess is, and what the search of it expected the opponent to
/// do next (its turns with their visits).
struct PvGuess {
    state: State,
    weight: f32,
    theirs: Vec<(RawTurn, u32)>,
}

/// The guesses kept from the last hidden tick, with the turn we sent on it.
struct PvGuesses {
    tick: i32,
    ours: RawTurn,
    guesses: Vec<PvGuess>,
}

thread_local! {
    static PV_GUESSES: std::cell::RefCell<std::collections::HashMap<(i64, usize), PvGuesses>> = std::cell::RefCell::new(std::collections::HashMap::new());
    static PV_KEPT: std::cell::RefCell<std::collections::HashMap<(i64, usize), PvKept>> = std::cell::RefCell::new(std::collections::HashMap::new());
    static PV_FLOWN: std::cell::RefCell<std::collections::HashMap<(i64, usize), PvFlown>> = std::cell::RefCell::new(std::collections::HashMap::new());
    pub static PV_ORACLE: std::cell::RefCell<Option<State>> = const { std::cell::RefCell::new(None) };
    /// For measuring only: the arena's true state, to score the guesses of `tree_pv_fog_ticks`
    /// (it changes no decision).
    pub static PV_TRUTH: std::cell::RefCell<Option<State>> = const { std::cell::RefCell::new(None) };
    /// `tree_pv_known`: the tick the two fighters last saw each other, and both as they were then.
    /// `tree_pv_roam`: the walk a fighter is on: the tick it last stepped on it, its goal, the
    /// ticks it has left, and whether the goal is the opponent (it then follows the belief).
    static PV_ROAM: std::cell::RefCell<std::collections::HashMap<(i64, usize), (i32, victris_engine::P, i32, bool)>> = std::cell::RefCell::new(std::collections::HashMap::new());
    static PV_SEEN: std::cell::RefCell<std::collections::HashMap<(i64, usize), (i32, [victris_engine::state::Fighter; 2])>> = std::cell::RefCell::new(std::collections::HashMap::new());
}

/// A tick the playbook does not decide (the arena's replayed start of a game, `play_from`): what
/// `decide` would have kept of it for later ticks. Today that is the last sighting of the
/// opponent, for `tree_pv_known`.
pub fn watch(t: &Tracker, view: &View, pb: &Playbook) {
    if pb.tree_pv_known {
        if let Some(s) = t.belief {
            pv_seen_note(t, &s, view.enemy.is_some());
        }
    }
}

/// `tree_pv_known`: keeps the last sighting up to date. Called on every decision, before any
/// of them can return (and by `watch` on a tick that is not decided).
fn pv_seen_note(t: &Tracker, s: &State, visible: bool) {
    let key = (t.seed, t.me);
    PV_SEEN.with(|m| {
        let mut m = m.borrow_mut();
        if visible {
            m.insert(key, (s.tick, s.fighters));
        } else if m.get(&key).map(|r| r.0 >= s.tick).unwrap_or(false) {
            // a record from another match with this seed
            m.remove(&key);
        }
    });
}

/// `tree_pv_known`: what the fighters know of each other at a root where the opponent is out of
/// sight (in sight the search works it out itself): both as they were when they last saw each
/// other, and the ticks since. Before they have met, as they started.
pub fn pv_known(t: &Tracker, pb: &Playbook, s: &State) -> Option<victris_engine::pvnet::Known> {
    if !pb.tree_pv_known {
        return None;
    }
    use victris_engine::pvnet::Known;
    match PV_SEEN.with(|m| m.borrow().get(&(t.seed, t.me)).copied()) {
        Some((tick, seen)) if tick < s.tick => Some(Known { seen, age: (s.tick - tick).clamp(1, u16::MAX as i32) as u16, believed: false }),
        _ if t.from_spawn => Some(Known { seen: t.engine.new_match(t.seed).fighters, age: (s.tick + 1).clamp(1, u16::MAX as i32) as u16, believed: false }),
        _ => Some(Known { seen: s.fighters, age: 1, believed: false }),
    }
}

/// With `tree_pv_mix`: turns that were drawn, and of those the ones that sent another turn than the most visited one.
pub static PV_MIX_STATS: [std::sync::atomic::AtomicU64; 2] = [const { std::sync::atomic::AtomicU64::new(0) }; 2];

/// How good the guesses at the hidden opponent were, summed over an arena run: hidden ticks
/// decided over guesses; the weight (in millionths) the guesses gave the tile the opponent
/// really stood on; ticks the likeliest guess was that tile; ticks it was within one tile of
/// it; the same two for the tracker's ghost; guesses searched; and guesses that stood on a
/// tile we could see (there should be none).
pub static PV_GUESS_STATS: [std::sync::atomic::AtomicU64; 8] = [const { std::sync::atomic::AtomicU64::new(0) }; 8];
/// Counters of the `tree_pv_plan` decisions on ticks we could step: decisions, the ones that
/// took a step, walks tried.
pub static PV_PLAN_STATS: [std::sync::atomic::AtomicU64; 3] = [const { std::sync::atomic::AtomicU64::new(0) }; 3];

/// What the tree search found at the root of its latest decision on this thread: the position
/// it searched (the tracker's belief), each side's turns with their visits and average result
/// in hp for that side, the average result for fighter 0, and the iterations run and reused.
/// Only tools that show the search's thinking read it (`playground/`); the bot never does.
pub struct RootSeen {
    pub root: State,
    pub acts: [Vec<(RawTurn, u32, f64)>; 2],
    pub value: f64,
    pub sims: u32,
    pub reused: u32,
    /// with `tree_pv_weigh`: our turns as `pvsearch::Search::weigh` left them, the one played
    /// first; empty otherwise
    pub weighed: Vec<victris_engine::pvsearch::WeighedTurn>,
    /// with `tree_pv_mix`: the solved table's shares and gain, where there was one
    pub mixed: Option<victris_engine::mixturn::Mixed>,
    /// The learned search's turns with the visits each one earned (`Search::root_earned`:
    /// without the visits a turn got only for being tried), for the arena's lessons; over
    /// guesses at a hidden opponent, our turns' earned visits pooled as the lines are. Empty
    /// where the decision was not the learned search's.
    pub earned: [Vec<(RawTurn, f32)>; 2],
}

thread_local! {
    pub static LAST_ROOT: std::cell::RefCell<Option<RootSeen>> = const { std::cell::RefCell::new(None) };
    /// For measuring only (set when the arena or `rehunt` hands over the true state): how the
    /// last decision over guesses at a hidden opponent stood against where it really was.
    pub static PV_GUESS_LAST: std::cell::Cell<Option<GuessSeen>> = const { std::cell::Cell::new(None) };
}

/// `PV_GUESS_LAST`: the weight the guesses searched put on the opponent's true tile, how many
/// tiles the likeliest guess was off, how many guesses were searched, how many tiles the
/// tracker holds possible, and whether the true tile is one of them.
#[derive(Clone, Copy, Debug)]
pub struct GuessSeen {
    pub on_truth: f32,
    pub off_by: i32,
    pub guesses: u32,
    pub possible: u32,
    pub truth_possible: bool,
}

pub fn decide(t: &Tracker, view: &View, pb: &Playbook) -> Decision {
    let started = Instant::now();
    let d = decide_inner(t, view, pb, started);
    t.charge_think(started.elapsed());
    d
}

/// Starts opening what the playbook's searches need of the GPU, if that has not begun, and returns at
/// once. The bot does so when it starts, a few seconds before it can have a match.
pub fn warm(pb: &Playbook) {
    if !pb.tree_pv_gpu_dir.is_empty() {
        crate::gpu::warm(&pb.tree_pv_gpu_dir);
        if flow_on(pb) {
            crate::gpuflow::warm(&pb.tree_pv_gpu_dir, pb.flow_ways());
        }
    }
}

/// Reads the networks the playbook's searches use on the processor, every map's, on a thread of its own, before the
/// first match: a big one is 10 MB of text, which at the first decision on its map would cost ticks. Then it works
/// out the aims of the shots past corners and off walls (`MapData::work_out_shots`), some seconds a map: the searches
/// of the first match met them one tile after the other, and a turn could take 1.3 s in place of 450 ms.
pub fn read_ahead(pb: &Playbook) {
    let pb = pb.clone();
    std::thread::spawn(move || {
        read_networks(&pb);
        // (a thread a map: the first match can be seconds away)
        std::thread::scope(|sc| {
            for map in victris_engine::shipped::MAP_NAMES {
                sc.spawn(|| work_out_shots(&pb, map));
            }
        });
    });
}

fn read_networks(pb: &Playbook) {
    for map in victris_engine::shipped::MAP_NAMES {
        let dir = pb.on_map(map).tree_pv_dir;
        if !dir.is_empty() {
            pv_net(&format!("{dir}/{map}.json"));
        }
    }
}

/// The aims past corners and off walls that the playbook's searches on `map` ask for, all of them.
fn work_out_shots(pb: &Playbook, map: &str) {
    let on = pb.on_map(map);
    if on.setup_value > 0.0 || on.setup_share > 0.0 {
        setup_book(&on, &Engine::shipped(map));
    }
    if !on.layers.is_empty() {
        crate::layers::work_out(&on, &Engine::shipped(map));
    }
    if on.plan_within > 0.0 || on.plan_price > 0.0 {
        crate::strategy::work_out(&on, &Engine::shipped(map));
    }
    if crate::dark::on(&on) {
        crate::dark::work_out(&Engine::shipped(map));
        // (a bot on the ladder goes on without the lists; games between playbooks don't: `ready`)
        if let Err(what) = crate::dark::settle(&on, &Engine::shipped(map)) {
            eprintln!("{map} is played without its setups lists: {what}");
        }
    }
    let level = [0, 1].map(|me| on.corner_for(me, map)).concat().into_iter().max().unwrap_or(0);
    if level > 0 && !on.tree_pv_dir.is_empty() {
        Engine::shipped(map).map.work_out_shots(level > 1);
    }
}

/// `read_ahead`'s work on the maps named, done when it returns: for matches between playbooks, whose
/// moves are to take what they take in a bot that has been up for a minute.
pub fn ready(pb: &Playbook, maps: &[String]) {
    read_networks(pb);
    for map in maps {
        work_out_shots(pb, map);
        crate::dark::settle(&pb.on_map(map), &Engine::shipped(map)).unwrap_or_else(|what| panic!("{what}"));
    }
}

fn decide_inner(t: &Tracker, view: &View, pb: &Playbook, started: Instant) -> Decision {
    let idle = Decision { turn: RawTurn::IDLE, sims: 0, score: 0.0, note: "cannot act" };
    let Some(s) = t.belief else { return idle };
    let e = &t.engine;
    let me = t.me;
    let my = s.fighters[me];
    let en = s.fighters[1 - me];
    if pb.tree_pv_known {
        pv_seen_note(t, &s, view.enemy.is_some());
    }
    // (at the match's first decision, seen or not, where nobody did it before)
    warm(pb);
    // standing in the opponent's frostburst before it goes off
    let frosted = s.areas().iter().any(|b| b.owner as usize != me && t.engine.map.in_blast(b.pos, b.radius, my.pos));
    if my.state != FState::Idle {
        let near = t.enemy_last_seen.map_or(pb.tree_pv_open && t.from_spawn, |(tick, _)| s.tick - tick <= pb.tree_pv_fog_ticks as i32);
        let map = pb.tree_pv_fog_maps.is_empty() || pb.tree_pv_fog_maps.iter().any(|m| *m == e.map.name);
        if pb.tree_pv_carry && pb.search && view.enemy.is_none() && near && map && !pb.tree_pv_dir.is_empty() {
            if let Some(net) = pv_net(&format!("{}/{}.json", pb.tree_pv_dir, e.map.name)) {
                let short = Playbook { tree_iters: (pb.tree_iters / 8).max((pb.tree_iters > 0) as u32), ..pb.clone() };
                let _ = pv_guess_decide(t, &short, net, &s, started, t.think_cap_ms(pb.tree_ms) / 8);
            }
        }
        // (with the other in sight the learned search goes on with its tree, in which our only turn is this one, and the next search goes on from there)
        let goes_on = view.enemy.is_some() && my.alive && en.alive && pb.search && pb.tree_ms > 0 && pb.layers.is_empty() && !pb.tree_pv_dir.is_empty();
        if !goes_on || pv_net(&format!("{}/{}.json", pb.tree_pv_dir, e.map.name)).is_none() || t.think_cap_ms(pb.tree_ms) < 20 {
            return idle;
        }
    }
    // The opening book, while we are on its line and the opponent is out of sight (it only
    // places us; once the opponent is seen, the search decides).
    if let (Some(line), None) = (pb.book.get(&format!("{}/{}", e.map.name, me + 1)), view.enemy.as_ref()) {
        if let Some((_, _, turn)) = line.iter().find(|(tick, pos, _)| *tick == s.tick && *pos == my.pos) {
            return Decision { turn: RawTurn::from_json(Some(turn), &e.rules), sims: 0, score: 0.0, note: "book" };
        }
    }
    let k = kit(e);
    let visible = view.enemy.is_some();
    // The tree search as the whole brain: both sides search for their best move on the
    // exact engine for `tree_ms`, and we play our most visited turn. Only with `search` on:
    // the gateway's quick fallback calls us with `search` off and wants the plain heuristic.
    let guessed = pb.tree_fog > 0 && t.enemy_last_seen.map(|(tick, _)| s.tick - tick <= pb.tree_fog).unwrap_or(s.tick <= pb.tree_fog);
    // `tree_pv_fog`: on a map with a network the learned search takes every tick out of sight,
    // with no need for `tree_fog`.
    let pv_hidden = !visible && pb.tree_pv_fog && !pb.tree_pv_dir.is_empty() && pv_net(&format!("{}/{}.json", pb.tree_pv_dir, e.map.name)).is_some();
    // `tree_pv_fog_ticks`: for that many ticks after the opponent was last seen, the learned
    // search decides over its own guesses of where the opponent stands.
    let pv_guess = !visible
        && pb.tree_pv_fog_ticks > 0
        && (pb.tree_pv_fog_maps.is_empty() || pb.tree_pv_fog_maps.iter().any(|m| *m == e.map.name))
        && !pb.tree_pv_dir.is_empty()
        && t.enemy_last_seen.map(|(tick, _)| s.tick - tick <= pb.tree_pv_fog_ticks as i32).unwrap_or(false)
        && pv_net(&format!("{}/{}.json", pb.tree_pv_dir, e.map.name)).is_some();
    // `tree_pv_open`: the same before the opponent has been seen at all; the guesses then
    // start from its spawn.
    let pv_open = !visible && pb.tree_pv_open && t.from_spawn && t.enemy_last_seen.is_none() && !pb.tree_pv_dir.is_empty() && pv_net(&format!("{}/{}.json", pb.tree_pv_dir, e.map.name)).is_some();
    let pv_guess = pv_guess || pv_open;
    if visible && pb.search && !pb.layers.is_empty() {
        if let Some((turn, hp)) = crate::layers::turn(pb, e, &s, me, t.seed, t.think_cap_ms(pb.tree_ms) as u32) {
            return Decision { turn, sims: 0, score: hp as f64, note: "layers" };
        }
    }
    if pb.tree_ms > 0 && pb.search && (visible || guessed || pv_hidden || pv_guess) && t.think_cap_ms(pb.tree_ms) >= 20 {
        let mut cfg = victris_engine::mcts::Config { depth: pb.tree_depth, value_weight: pb.tree_value, value_gen: pb.tree_gen as usize, lead: pb.tree_lead, quiet_slam: pb.tree_slam, own_priors: pb.tree_own_priors, dash_burst: pb.tree_dash_burst, lead_mask: if pb.tree_lead_them { 1u8 << (1 - me) } else { 0 }, expand_at: pb.tree_expand_at, max_nodes: pb.tree_max_nodes, quiet: pb.tree_quiet, c: pb.tree_c, even: pb.tree_even as f32, ..Default::default() };
        if pb.tree_value != 0.0 || pb.tree_net != 0.0 || pb.tree_net_hp != 0.0 || pb.tree_net_value != 0.0 {
            cfg.buff_value = 0.0;
        }
        cfg.net_weight = pb.tree_net;
        cfg.net_hp = pb.tree_net_hp;
        cfg.net_value = pb.tree_net_value;
        cfg.net_cap = pb.tree_net_cap;
        cfg.plans = pb.tree_plans;
        cfg.plan_playout = pb.tree_plan_playout;
        cfg.win_shape = pb.tree_win_shape;
        cfg.slam_value = pb.tree_slam_value;
        cfg.loaded_value = pb.tree_loaded_value;
        cfg.heal_value = pb.tree_heal_value;
        cfg.strategy = pb.tree_strategy;
        cfg.slam_prior = pb.tree_slam_prior as f32;
        cfg.strategy_prior = pb.tree_strategy_prior as f32;
        cfg.calib = pb.tree_calib;
        cfg.deadline_k = pb.tree_deadline_k as usize;
        cfg.deadline_ext = pb.tree_deadline_ext as i32;
        if !pb.tree_raw_dir.is_empty() {
            cfg.raw_net = raw_net(&format!("{}/{}.json", pb.tree_raw_dir, e.map.name));
        }
        if !pb.tree_turn_model.is_empty() {
            if let Some(w) = turn_model(&pb.tree_turn_model) {
                cfg.turn_w = [Some(w), Some(w)];
            }
        }
        for (k, w) in pb.tree_strategy_w.iter().take(5).enumerate() {
            cfg.strategy_w[k] = *w;
        }
        cfg.strategy_side = if pb.tree_strategy_own { me as u8 } else { 2 };
        cfg.force_mode = victris_engine::strategy::MODE_NAMES.iter().position(|n| *n == pb.tree_strategy_force).map(|i| i as u8 + 1).unwrap_or(0);
        for (k, g) in pb.tree_phase_gens.iter().take(victris_engine::valuefeat::PHASES).enumerate() {
            cfg.phase_gens[k] = *g;
        }
        if pb.tree_depth_buff > 0 && s.fighters.iter().any(|f| f.power_until != NO_BUFF && f.power_until > s.tick) {
            cfg.depth = pb.tree_depth_buff;
            if pb.tree_quiet_buff > 0 {
                cfg.quiet = pb.tree_quiet_buff;
            }
        }
        // The think time, cut down when the match budget could not carry it to the tick limit.
        let deadline = t.think_cap_ms(pb.tree_ms);
        // Out of sight, each search gets its own guess at where the opponent stands: the
        // first the tracker's ghost, the others a tile drawn from those it could be on. The
        // turns at the root are then pooled by turn, so a move good against most of the
        // guesses wins. (In sight every search starts from the same state.)
        let root_for = |k: u32| -> victris_engine::State {
            if visible || k == 0 {
                return s;
            }
            let w = e.map.w;
            let tiles: Vec<P> = t.possible.iter().enumerate().filter(|(_, b)| **b).map(|(i, _)| [(i as i32) % w, (i as i32) / w]).collect();
            if tiles.is_empty() {
                return s;
            }
            let mut rng = 0x9e3779b97f4a7c15u64.wrapping_mul(k as u64 + 7) ^ ((s.tick as u64) << 20) | 1;
            let pick = tiles[((victris_engine::clone::next(&mut rng) * tiles.len() as f32) as usize).min(tiles.len() - 1)];
            let mut st = s;
            st.fighters[1 - me].pos = pick;
            st
        };
        // Out of sight a thread can also split its time over several guesses
        // (`tree_fog_samples`), each searched on its own and pooled turn by turn.
        let per_thread = if visible { 1 } else { pb.tree_fog_samples.max(1) };
        let pool = |into: &mut victris_engine::mcts::RootResult, r: &victris_engine::mcts::RootResult| {
            for x in 0..2 {
                for b in r.acts[x].iter() {
                    match into.acts[x].iter_mut().find(|a| a.0 == b.0) {
                        Some(a) => {
                            let n = a.1 + b.1;
                            if n > 0 {
                                a.2 = (a.2 * a.1 as f64 + b.2 * b.1 as f64) / n as f64;
                            }
                            a.1 = n;
                        }
                        None => into.acts[x].push(*b),
                    }
                }
            }
        };
        // The starting states, made here: the tracker cannot be shared between threads.
        let starts: Vec<victris_engine::State> = (0..pb.tree_threads.max(1) * per_thread).map(root_for).collect();
        // The learned search, when this map has a network and the opponent is in sight. Out of
        // sight the searches below still decide (they search over guesses of where it is),
        // unless `tree_pv_fog` gives those ticks to the learned search too.
        let pv = if (visible || pv_hidden || pv_guess) && !pb.tree_pv_dir.is_empty() { pv_net(&format!("{}/{}.json", pb.tree_pv_dir, e.map.name)) } else { None };
        if let Some(net) = pv {
            if pv_guess {
                return pv_guess_decide(t, pb, net, &s, started, deadline).unwrap_or(idle);
            }
            if !visible {
                // One search for each guess at where the opponent stands, an equal share of the
                // time each, and our turns pooled by turn: a turn good against most guesses wins.
                // No tree is kept: next tick's guesses are other states.
                crate::chip::think(1, || chip_need(t, &s, visible, pb, deadline, &[]));
                PV_KEPT.with(|k| k.borrow_mut().remove(&(t.seed, me)));
                PV_FLOWN.with(|k| k.borrow_mut().remove(&(t.seed, me)));
                // For measuring only: the arena can hand over the true state (`ARENA_ORACLE`), to
                // see what a perfect guess at the hidden opponent would be worth. Never set live.
                let starts: Vec<victris_engine::State> = match PV_ORACLE.with(|o| *o.borrow()) {
                    Some(truth) => vec![truth],
                    None => starts.clone(),
                };
                let begun = started.elapsed().as_millis() as u64;
                let n = starts.len().max(1);
                let share = if pb.tree_iters > 0 { (pb.tree_iters / n as u32).max(1) } else { 0 };
                let mut pooled: Vec<(RawTurn, u32, f32)> = Vec::new();
                let mut first: Option<([Vec<(RawTurn, u32, f64)>; 2], f64)> = None;
                let mut done = 0u32;
                for (j, root) in starts.iter().enumerate() {
                    let until = begun + deadline.saturating_sub(begun) * (j as u64 + 1) / n as u64;
                    let mut search = victris_engine::pvsearch::Search::new(e, net, victris_engine::pvsearch::PvConfig { known: pb.tree_pv_known, reach: pb.tree_pv_frost_reach, whole: pb.tree_pv_whole_list, dodge: pb.tree_pv_dodge, dodge_into: pb.tree_pv_dodge_into, even_root: pb.wide_root(), c: pb.pull(), ..Default::default() });
                    search.root_known = pv_known(t, pb, &s);
                    pv_model(&mut search, pb, &e.map.name, me);
                    let mut mine = 0u32;
                    loop {
                        let chunk = if share > 0 { (share - mine).min(500) } else { 500 };
                        search.iterate(root, chunk);
                        mine += chunk;
                        if (share > 0 && mine >= share) || started.elapsed().as_millis() as u64 >= until {
                            break;
                        }
                    }
                    done += mine;
                    let r = search.root();
                    for a in r[me].iter() {
                        match pooled.iter_mut().find(|b| b.0 == a.0) {
                            Some(b) => {
                                let sum = b.1 + a.1;
                                if sum > 0 {
                                    b.2 = (b.2 * b.1 as f32 + a.2 * a.1 as f32) / sum as f32;
                                }
                                b.1 = sum;
                            }
                            None => pooled.push(*a),
                        }
                    }
                    if j == 0 {
                        let wide = |x: usize| r[x].iter().map(|a| (a.0, a.1, a.2 as f64)).collect::<Vec<_>>();
                        first = Some(([wide(0), wide(1)], search.value() as f64));
                    }
                }
                let Some((turn, _, q)) = pooled.iter().max_by_key(|a| a.1).copied() else { return idle };
                if let Some((acts, value)) = first {
                    LAST_ROOT.with(|l| *l.borrow_mut() = Some(RootSeen { root: s, acts, value, sims: done, reused: 0, weighed: Vec::new(), mixed: None, earned: Default::default() }));
                }
                return Decision { turn, sims: done, score: q as f64, note: "pv-fog" };
            }
            let key = (t.seed, me);
            let kept = PV_KEPT.with(|k| k.borrow_mut().remove(&key));
            let flown = PV_FLOWN.with(|k| k.borrow_mut().remove(&key));
            // (by reference: Rust 1.93.1 stops with an internal error at a closure that ends in `..held`)
            let held = &root_of(t, pb, &s);
            let config = |nodes: u32| victris_engine::pvsearch::PvConfig { tactics: tactics(pb, e), lead_at: pb.tree_pv_lead, rays: pb.tree_pv_rays as usize, frosts: pb.tree_pv_frosts as usize, max_nodes: nodes as usize, blind: pb.blind_for(me), corner: pb.corner_for(me, &e.map.name), known: pb.tree_pv_known, reach: pb.tree_pv_frost_reach, whole: pb.tree_pv_whole_list, dodge: pb.tree_pv_dodge, dodge_into: pb.tree_pv_dodge_into, even_root: pb.wide_root(), c: pb.pull(), ..*held };
            // everything but the tree on the GPU
            let mut silent = false;
            if let Some(mut seat) = flow_on(pb).then(|| crate::gpuflow::seat(&pb.tree_pv_gpu_dir, pb.flow_ways(), e, flown.as_ref().map(|k| k.stamp))).flatten() {
                let lines = if pb.tree_iters > 0 { pb.tree_iters } else { u32::MAX };
                seat.weight = stake(t, &s);
                let from = flown.filter(|k| k.tick + 1 == s.tick).map(|k| k.root);
                let begins = |root: &[(RawTurn, u32, f32)]| crate::chip::think(1, || chip_need(t, &s, visible, pb, deadline.saturating_sub(started.elapsed().as_millis() as u64), root));
                // with `tree_pv_mix`, that share of the lines (or of the time) is held back for it
                let mix = (pb.tree_pv_mix > 0.0).then(|| crate::gpuflow::Mix { me, how: pb.mix_how(), share: pb.tree_pv_mix, back: std::time::Duration::from_millis((deadline as f64 * pb.tree_pv_mix).round() as u64) });
                let found = seat.search(e, None, &s, &config(pb.tree_pv_flow_nodes), from.as_ref(), lines, Some(started + std::time::Duration::from_millis(deadline)), Some((me, &begins)), mix);
                silent = matches!(found, Err(crate::gpuflow::Nothing::Silent));
                if let Ok(f) = found {
                    // the tree of the last tick's other search is of no use any more, and the time is up:
                    // giving back its hundreds of thousands of positions takes 12 to 50 ms
                    if let Some(k) = kept {
                        std::thread::spawn(move || drop(k));
                    }
                    let Some((turn, q)) = pv_turn(t, pb, &s, &f.root, f.mixed.as_ref()) else { return idle };
                    if let Some(stamp) = f.stamp {
                        let theirs = f.root[1 - me].iter().map(|a| (a.0, a.1)).collect();
                        PV_FLOWN.with(|k| {
                            let mut k = k.borrow_mut();
                            k.retain(|other, _| other.0 == key.0);
                            k.insert(key, PvFlown { tick: s.tick, root: s, ours: turn, stamp, theirs });
                        });
                    }
                    let wide = |x: usize| f.root[x].iter().map(|a| (a.0, a.1, a.2 as f64)).collect::<Vec<_>>();
                    LAST_ROOT.with(|l| *l.borrow_mut() = Some(RootSeen { root: s, acts: [wide(0), wide(1)], value: f.value as f64, sims: f.lines, reused: f.reused, weighed: Vec::new(), mixed: f.mixed, earned: f.earned }));
                    return Decision { turn, sims: f.lines + f.reused, score: q as f64, note: if f.stamp.is_some() { "pv-gpu-flow" } else { "pv-gpu-flow-late" } };
                }
            }
            // the big network on the GPU, when this map has one and the GPU is well
            let seat = if silent || pb.tree_pv_known || !pb.tree_pv_model_dir.is_empty() { None } else { crate::gpu::seat(&pb.tree_pv_gpu_dir, &e.map.name) };
            let search_with = |net: &'static victris_engine::pvnet::PvNet, nodes: u32| victris_engine::pvsearch::Search::new(e, net, config(nodes));
            let mut big = seat.is_some();
            let mut search = match &seat {
                Some(b) => search_with(b.net(), pb.tree_pv_gpu_nodes),
                None => search_with(net, pb.tree_pv_nodes),
            };
            pv_model(&mut search, pb, &e.map.name, me);
            let mut reused = 0u32;
            if let Some(k) = kept {
                if k.tick + 1 == s.tick && k.big == big {
                    search.start_from(k.tree);
                    if search.advance_to(&k.root, &s) {
                        reused = search.visits();
                    }
                }
            }
            crate::chip::think(1, || {
                let root = if reused > 0 { std::mem::take(&mut search.root()[me]) } else { Vec::new() };
                chip_need(t, &s, visible, pb, deadline.saturating_sub(started.elapsed().as_millis() as u64), &root)
            });
            // with `tree_pv_mix` or `tree_pv_weigh`, that share of the lines (or of the time) is held back for it
            let hold = if pb.tree_pv_mix > 0.0 { pb.tree_pv_mix } else { pb.tree_pv_weigh.clamp(0.0, 0.5) };
            let (plain_iters, plain_until) = (((pb.tree_iters as f64) * (1.0 - hold)).round() as u32, ((deadline as f64) * (1.0 - hold)) as u64);
            let threads = pb.tree_pv_threads.max(1) as usize;
            let mut done = 0u32;
            let mut note = if big { "pv-gpu" } else { "pv" };
            let mut finished = false;
            if let Some(b) = &seat {
                let count = if pb.tree_iters > 0 { plain_iters.max(1) } else { u32::MAX };
                // the lines still out when the time is up are left out: a few hundred of the move's
                // tens of thousands, and waiting for them took 5 ms on a quiet machine, 20 on a busy one
                let until = started + std::time::Duration::from_millis(plain_until);
                let how = victris_engine::pvsearch::Batching { grace: std::time::Duration::ZERO, ..gpu_batching(pb, pb.tree_pv_flight as usize) };
                let r = search.iterate_batched(&s, count, gpu_cores(pb), Some(until), b.gpu(), how);
                done = r.lines;
                finished = !r.gave_up;
                if r.gave_up {
                    b.stalled();
                    // The tree is whole. With enough of the think time left, today's search starts
                    // afresh; with little left, a few more lines in this tree are worth more.
                    if (started.elapsed().as_millis() as u64) + 100 < plain_until || search.visits() < 1000 {
                        search = search_with(net, pb.tree_pv_nodes);
                        (big, reused, done, note) = (false, 0, 0, "pv-gpu-lost");
                    } else {
                        note = "pv-gpu-late";
                    }
                }
            }
            if finished {
            } else if threads > 1 {
                // the threads stop at the count or the time themselves
                let count = if pb.tree_iters > 0 { plain_iters.max(1) } else { u32::MAX };
                done += search.iterate_threads(&s, count, threads, Some(started + std::time::Duration::from_millis(plain_until)));
            } else {
                while pb.tree_iters > 0 {
                    let chunk = plain_iters.max(1).saturating_sub(done).min(500);
                    search.iterate(&s, chunk);
                    done += chunk;
                    if done >= plain_iters || started.elapsed().as_millis() as u64 >= plain_until {
                        break;
                    }
                }
                if pb.tree_iters == 0 {
                    done += lines_by(&mut search, &s, started + std::time::Duration::from_millis(plain_until));
                }
            }
            let root = search.root();
            let (value, earned) = (search.value() as f64, search.root_earned());
            let mut mixed = None;
            if pb.tree_pv_mix > 0.0 {
                let how = pb.mix_how();
                let table = victris_engine::mixturn::Table::of(e, &s, &root, me, &how, &|i, j| search.pair(i, j));
                if let Some(table) = table {
                    let (lines, until) = if pb.tree_iters > 0 { (pb.tree_iters.saturating_sub(done), None) } else { (u32::MAX, Some(started + std::time::Duration::from_millis(deadline))) };
                    done += search.fill_pairs(&s, &table.pairs(), how.floor, lines, until);
                    mixed = table.solve(&how, &|i, j| search.pair(i, j));
                }
            }
            let Some((mut turn, mut q)) = pv_turn(t, pb, &s, &root, mixed.as_ref()) else { return idle };
            let mut weighed: Vec<victris_engine::pvsearch::WeighedTurn> = Vec::new();
            if pb.tree_pv_weigh > 0.0 && pb.tree_pv_mix <= 0.0 {
                // by time, the weighing (one thread) gets the lines one thread does in its share of the tick
                let lines = if pb.tree_iters > 0 { pb.tree_iters.saturating_sub(done) } else { ((done as f64) * hold / (1.0 - hold) / threads as f64).round() as u32 };
                weighed = search.weigh(&s, me, lines.max(1), pb.tree_pv_trust as f32);
                done += lines.max(1);
                if let Some(first) = weighed.first() {
                    (turn, q) = (first.turn, first.worth);
                }
            }
            let wide = |x: usize| root[x].iter().map(|a| (a.0, a.1, a.2 as f64)).collect::<Vec<_>>();
            LAST_ROOT.with(|l| *l.borrow_mut() = Some(RootSeen { root: s, acts: [wide(0), wide(1)], value, sims: done, reused, weighed, mixed, earned }));
            let tree = search.into_tree();
            PV_KEPT.with(|k| {
                let mut k = k.borrow_mut();
                // a tree is only ever used at the next tick of its own match: those of other
                // matches go now (they used to stay until 16 had piled up, each a finished
                // match's last tree, hundreds of megabytes together)
                k.retain(|other, _| other.0 == key.0);
                k.insert(key, PvKept { tick: s.tick, root: s, ours: turn, big, tree });
            });
            return Decision { turn, sims: done + reused, score: q as f64, note };
        }
        crate::chip::think(1, || chip_need(t, &s, visible, pb, deadline, &[]));
        if pb.tree_reuse && pb.tree_threads <= 1 && per_thread == 1 && visible {
            // One search, seeded with the branch of last tick's tree that the game went into.
            let key = (t.seed, me);
            let kept = KEPT.with(|k| k.borrow_mut().remove(&key));
            let mut search = victris_engine::mcts::Search::new(e, cfg);
            search.start();
            let mut reused = 0u32;
            if let Some(k) = kept {
                if k.tick + 1 == s.tick {
                    search.start_from(k.tree);
                    match search.reroot(&k.root, me, &k.ours, &s) {
                        Some(sub) => {
                            reused = sub.visits();
                            search.start_from(sub);
                        }
                        None => search.start(),
                    }
                }
            }
            let mut done = 0u32;
            loop {
                let chunk = if pb.tree_iters > 0 { (pb.tree_iters - done).min(1000) } else { 1000 };
                search.iterate(&s, [None, None], chunk);
                done += chunk;
                if (pb.tree_iters > 0 && done >= pb.tree_iters) || started.elapsed().as_millis() as u64 >= deadline {
                    break;
                }
            }
            let root = search.result();
            dump_visits(e, &s, me, &root.acts[me]);
            dump_root(e, &s, root.value);
            let Some((turn, _, q)) = root.acts[me].iter().max_by_key(|a| a.1).copied() else { return idle };
            LAST_ROOT.with(|l| *l.borrow_mut() = Some(RootSeen { root: s, acts: root.acts, value: root.value, sims: done, reused, weighed: Vec::new(), mixed: None, earned: Default::default() }));
            let tree = search.into_tree();
            KEPT.with(|k| {
                let mut k = k.borrow_mut();
                if k.len() > 16 {
                    k.clear();
                }
                k.insert(key, Kept { tick: s.tick, root: s, ours: turn, tree });
            });
            return Decision { turn, sims: done + reused, score: q, note: "tree" };
        }
        let run = |cfg: victris_engine::mcts::Config, thread: u32| {
            let mut solved: Option<RawTurn> = None;
            let mut out: Option<victris_engine::mcts::RootResult> = None;
            let mut done = 0u32;
            let begun = started.elapsed().as_millis() as u64;
            for j in 0..per_thread {
                let root = starts[(thread + j * pb.tree_threads.max(1)) as usize];
                // this guess's share of the time left
                let until = begun + (deadline.saturating_sub(begun)) * (j as u64 + 1) / per_thread as u64;
                let mut search = victris_engine::mcts::Search::new(e, cfg);
                search.start();
                // sized by lines (`tree_iters`), each guess on each thread gets its share of them,
                // as the search in sight does; else it runs until its share of the time is up
                let share = if pb.tree_iters > 0 { (pb.tree_iters / (per_thread as u32 * pb.tree_threads.max(1))).max(1000) } else { u32::MAX };
                let mut mine = 0u32;
                loop {
                    search.iterate(&root, [None, None], 1000);
                    done += 1000;
                    mine += 1000;
                    if mine >= share || started.elapsed().as_millis() as u64 >= until {
                        break;
                    }
                }
                let r = search.result();
                if pb.tree_solve > 0 && per_thread == 1 && pb.tree_threads <= 1 {
                    solved = search.root_solve(me, pb.tree_solve as usize, 2000);
                }
                match out.as_mut() {
                    None => out = Some(r),
                    Some(o) => pool(o, &r),
                }
            }
            (out.expect("at least one search"), done, solved)
        };
        let (root, done, solved) = if pb.tree_threads <= 1 {
            run(cfg, 0)
        } else {
            // Several searches side by side, each with its own jitter on the root priors
            // (and out of sight its own guesses); visits are added turn by turn.
            let results: Vec<_> = std::thread::scope(|scope| {
                let handles: Vec<_> = (0..pb.tree_threads)
                    .map(|k| {
                        let mut c = cfg;
                        c.noise_seed = if k == 0 { 0 } else { 0x9e3779b97f4a7c15u64.wrapping_mul(k as u64 + 1) ^ (s.tick as u64) };
                        let run = &run;
                        scope.spawn(move || run(c, k))
                    })
                    .collect();
                handles.into_iter().filter_map(|h| h.join().ok()).collect()
            });
            let mut it = results.into_iter();
            let Some((mut root, mut done, _)) = it.next() else { return idle };
            for (r, d, _) in it {
                done += d;
                pool(&mut root, &r);
            }
            (root, done, None)
        };
        dump_visits(e, &s, me, &root.acts[me]);
        let mut best = root.acts[me].iter().max_by_key(|a| a.1).copied();
        if let Some(turn) = solved {
            if let Some(a) = root.acts[me].iter().find(|a| a.0 == turn) {
                best = Some(*a);
            }
        }
        LAST_ROOT.with(|l| *l.borrow_mut() = Some(RootSeen { root: s, acts: root.acts, value: root.value, sims: done, reused: 0, weighed: Vec::new(), mixed: None, earned: Default::default() }));
        return match best {
            Some((turn, _, q)) => Decision { turn, sims: done, score: q, note: "tree" },
            None => idle,
        };
    }
    // `tree_pv_plan`: out of sight and past the learned search's guesses, the best walk by the
    // network's value instead of the hand-written policy below.
    if !visible && pb.tree_pv_plan > 0 && pb.search && !pb.tree_pv_dir.is_empty() && (pb.tree_pv_plan_maps.is_empty() || pb.tree_pv_plan_maps.iter().any(|m| *m == e.map.name)) {
        if let Some(net) = pv_net(&format!("{}/{}.json", pb.tree_pv_dir, e.map.name)) {
            if let Some(d) = pv_plan_decide(t, pb, net, &s) {
                return d;
            }
        }
    }
    let dist_now = chebyshev(my.pos, en.pos);

    // ---- our options: a movement (or none), then an attack (or none)
    let mut moves: Vec<(RawTurn, P, u8)> = vec![(RawTurn::IDLE, my.pos, 0)]; // (turn, tile we expect to end on, 0 stay / 1 step / 2 dash)
    for (d, tile) in &view.moves {
        moves.push((RawTurn::step(*d), *tile, 1));
    }
    for d in &view.dashes {
        moves.push((RawTurn::dash(d.dir), d.tile, 2));
    }
    #[derive(Clone, Copy, PartialEq)]
    enum Atk {
        None,
        Ranged,
        Frost,
        Repulsor,
    }
    let mut attacks = vec![Atk::None];
    if visible {
        if k.ranged.map(|a| my.cd_attack[a as usize] == 0).unwrap_or(false) {
            attacks.push(Atk::Ranged);
        }
        if k.repulsor.map(|a| my.cd_attack[a as usize] == 0).unwrap_or(false) && dist_now <= if pb.dash_slam { 5 } else { 2 } {
            attacks.push(Atk::Repulsor);
        }
        if let Some((a, range)) = k.frost {
            if my.cd_attack[a as usize] == 0 && dist_now <= range + 1 && dist_now >= 2 {
                attacks.push(Atk::Frost);
            }
        }
    }

    // ---- the opponent's possible movements this tick, by what we believe it has ready
    let mut replies: Vec<RawTurn> = vec![RawTurn::IDLE];
    if visible && en.state == FState::Idle {
        for d in 0..8u8 {
            if en.cd_move == 0 && !e.map.step_blocked(en.pos, d) {
                replies.push(RawTurn::step(d));
            }
            if en.cd_dash == 0 {
                replies.push(RawTurn::dash(d));
            }
        }
    }
    let en_ranged = visible && en.state == FState::Idle && k.ranged.map(|a| en.cd_attack[a as usize] == 0).unwrap_or(false);
    let en_repulsor = visible && en.state == FState::Idle && k.repulsor.map(|a| en.cd_attack[a as usize] == 0).unwrap_or(false);

    // ---- where we want to be
    let centre = e.map.center;
    let zone_now = s.zone_radius;
    let outside = |p: P, r: i32| chebyshev(p, centre) > r;
    let mut goal: Option<P> = None;
    let mut goal_note = "hold";
    if outside(my.pos, zone_now) || view.next_shrink.map(|(r, _)| outside(my.pos, r)).unwrap_or(false) {
        goal = Some(centre);
        goal_note = "zone";
    }
    if goal.is_none() {
        let missing = e.rules.max_hp - my.hp;
        let mut best: Option<(i32, P, &'static str)> = None;
        for (i, def) in e.map.pads.iter().enumerate() {
            let pad = s.pads[i];
            let d = chebyshev(my.pos, def.pos);
            // A step takes two ticks, so a pad d tiles away is 2d ticks off; with `pad_race`
            // we leave for a power pad in time to be on it when it appears.
            let racing = pb.pad_race && def.kind == PadKind::Power;
            let lead = if racing { 2 * d + 4 } else { 3 };
            let soon = pad.available || pad.respawn_tick - s.tick <= lead;
            let wanted = match def.kind {
                PadKind::Health => missing >= pb.health_pad_missing_hp,
                PadKind::Power => my.power_until == NO_BUFF,
            };
            let reach = if def.kind == PadKind::Health { 10 } else if racing { 9 } else { 7 };
            // Do not race the opponent to a pad it is clearly closer to. With `pad_bonus`
            // a power pad is only given up when the opponent is all but standing on it.
            let their_d = chebyshev(en.pos, def.pos);
            let contested = if pb.pad_bonus > 0.0 && def.kind == PadKind::Power {
                visible && their_d + 1 < d && their_d <= 1
            } else {
                visible && their_d + 1 < d
            };
            // Waiting on a pad that the next shrink leaves outside the zone costs more than it gives.
            let closing = racing && view.next_shrink.map(|(r, _)| outside(def.pos, r)).unwrap_or(false);
            if soon && wanted && d <= reach && !contested && !closing && !outside(def.pos, zone_now) && best.map(|(bd, _, _)| d < bd).unwrap_or(true) {
                best = Some((d, def.pos, if def.kind == PadKind::Health { "health pad" } else { "power pad" }));
            }
        }
        if let Some((_, p, note)) = best {
            goal = Some(p);
            goal_note = note;
        }
    }
    if goal.is_none() && !visible {
        // Head for where the opponent may be: the middle of the tiles it could be on.
        let (w, mut sx, mut sy, mut n) = (e.map.w, 0i64, 0i64, 0i64);
        for (i, b) in t.possible.iter().enumerate() {
            if *b {
                sx += (i as i32 % w) as i64;
                sy += (i as i32 / w) as i64;
                n += 1;
            }
        }
        let mid = if n > 0 { [(sx / n) as i32, (sy / n) as i32] } else { en.pos };
        let mut target = t.enemy_last_seen.map(|(_, p)| p).unwrap_or(mid);
        if n > 0 && !t.possible[(target[1] * w + target[0]) as usize] {
            target = mid;
        }
        if e.map.is_wall(target) || outside(target, zone_now) {
            target = centre;
        }
        goal = Some(target);
        goal_note = "seek";
    }
    let goal_dist = goal.map(|g| distances(e, g));
    let walk = |p: P| -> f64 {
        match &goal_dist {
            Some(d) => {
                let x = d[(p[1] * e.map.w + p[0]) as usize];
                if x == i32::MAX {
                    60.0
                } else {
                    x as f64
                }
            }
            None => 0.0,
        }
    };

    // ---- score every turn
    let mut sims = 0u32;
    let mut best: Option<(f64, RawTurn, &'static str)> = None;
    // A little seeded noise breaks ties differently each tick, so we do not pace in a loop.
    let mut noise_state = (t.seed as u64 ^ 0x9e37_79b9_7f4a_7c15).wrapping_mul(s.tick as u64 + 1) | 1;
    let mut noise = || {
        noise_state ^= noise_state << 13;
        noise_state ^= noise_state >> 7;
        noise_state ^= noise_state << 17;
        (noise_state % 1000) as f64 / 1000.0 * 0.05
    };
    let turns = |mine: RawTurn, theirs: RawTurn| if me == 0 { [mine, theirs] } else { [theirs, mine] };
    // With the search on and the opponent in view, turns are collected here and chosen
    // together as a matrix game: (turn, its own merits apart from the exchange, label).
    let matrix = pb.search && visible;
    let mut cands: Vec<(RawTurn, f64, &'static str)> = Vec::new();

    // The learned movement prior: the log probability that a strong bot makes this kind
    // of move here. It is not split among the moves of a kind: the search picks the
    // direction, the prior only weighs the kind (split, it favoured holding, the one
    // kind with a single move).
    let learned = if visible && (pb.move_prior_weight > 0.0 || pb.attack_prior_weight > 0.0) { Some(movemodel::feats(e, &s, me)) } else { None };
    let move_prior: Option<[f32; 5]> = match &learned {
        Some(f) if pb.move_prior_weight > 0.0 && my.cd_move == 0 => Some(movemodel::probs(f)),
        _ => None,
    };
    // The learned attack prior, as a bonus (or a price) on each kind of attack.
    let attack_prior = |which: usize| -> f64 {
        match &learned {
            Some(f) if pb.attack_prior_weight > 0.0 => pb.attack_prior_weight * movemodel::attack_log_odds(f, which),
            _ => 0.0,
        }
    };
    for (mv, dest, kind) in &moves {
        // Static terms for the tile we would end on.
        let mut place = 0.0;
        let can_step_next = *kind == 0 && my.cd_move <= 1;
        // What is already in the air: after this movement, how much of it can we still get
        // out of the way of? Play the next tick every way we could, then let it all land.
        {
            let mut after = s;
            e.step(&mut after, &turns(*mv, RawTurn::IDLE));
            sims += 1;
            let mut least = i32::MAX;
            if after.result.is_none() {
                // Escape plans: stand still, or keep walking one way whenever a step is
                // ready. Seven ticks covers a frostburst's whole fuse, slow included.
                for plan in 0..9u8 {
                    let mut f = after;
                    let mut lost = 0;
                    for _ in 0..7 {
                        if f.result.is_some() {
                            break;
                        }
                        let fm = &f.fighters[me];
                        let go = plan < 8 && fm.state == FState::Idle && fm.cd_move == 0 && !e.map.step_blocked(fm.pos, plan);
                        let t = if go { RawTurn::step(plan) } else { RawTurn::IDLE };
                        lost += e.step(&mut f, &turns(t, RawTurn::IDLE)).hp_lost[me];
                        sims += 1;
                    }
                    if f.result.is_some() && !f.fighters[me].alive {
                        lost += 1000;
                    }
                    least = least.min(lost);
                    if least == 0 {
                        break;
                    }
                }
            } else {
                least = 0;
            }
            place -= pb.incoming_weight * least as f64;
        }
        if outside(*dest, zone_now) {
            place -= 12.0;
        }
        if let Some((r, in_ticks)) = view.next_shrink {
            if outside(*dest, r) {
                place -= 6.0 * (1.0 - in_ticks as f64 / 25.0).max(0.2);
            }
        }
        place -= pb.goal_weight * walk(*dest);
        if pb.pad_bonus > 0.0 && my.power_until == NO_BUFF {
            if goal_note == "power pad" {
                place -= pb.pad_bonus / 8.0 * walk(*dest);
            }
            let on_pad = e.map.pads.iter().enumerate().any(|(i, def)| {
                def.kind == PadKind::Power && def.pos == *dest && (s.pads[i].available || s.pads[i].respawn_tick - s.tick <= 1)
            });
            if on_pad {
                place += pb.pad_bonus;
            }
        }
        if let Some(p) = &move_prior {
            let c = movemodel::class(*kind, my.pos, *dest, en.pos);
            place += pb.move_prior_weight * (p[c].max(1e-3) as f64).ln();
        }
        if *kind == 2 {
            place -= if frosted && pb.dash_cost_frosted >= 0.0 { pb.dash_cost_frosted } else { pb.dash_cost };
        }
        if visible {
            let d = chebyshev(*dest, en.pos);
            if goal.is_none() {
                place -= pb.distance_weight * (d as f64 - pb.preferred_distance).abs().min(6.0);
            }
            // Inside four tiles a shot arrives before a spent step comes back, so while the
            // opponent's shot is ready the step is our dodge: spend it only for a reason.
            if *kind == 1 && d <= 4 {
                let shot_ready = k.ranged.map(|a| en.cd_attack[a as usize] <= 1).unwrap_or(false);
                place -= if shot_ready { pb.step_cost_under_fire } else { pb.step_cost_near };
            }
            // Next to the opponent with a wall behind us is where a repulsor hurts most.
            if d <= 1 && k.repulsor.map(|a| en.cd_attack[a as usize] <= 1).unwrap_or(false) {
                let mut p = *dest;
                let mut slam = false;
                if let Some(dir) = octant(en.pos, *dest) {
                    for _ in 0..3 {
                        if e.map.step_blocked(p, dir) {
                            slam = true;
                            break;
                        }
                        p = add(p, DIR_VEC[dir as usize]);
                    }
                }
                place -= if slam { 8.0 } else { 1.5 };
            }
            // A step now leaves us unable to move next tick. If the opponent's shot is ready
            // and it can be within two tiles of us by then, that is a free hit for it.
            {
                let stuck_next = *kind != 0 || my.cd_move > 1;
                let shot_ready = k.ranged.map(|a| en.cd_attack[a as usize] <= 1).unwrap_or(false);
                if stuck_next && shot_ready && d <= pb.stuck_range {
                    place -= pb.stuck_penalty;
                }
            }
            // Their shot is spent for a few ticks and ours is not: this is when to close in,
            // so that we are within two tiles when they next cannot step.
            if pb.press_bonus > 0.0 {
                let their_shot_away = k.ranged.map(|a| en.cd_attack[a as usize] >= 3).unwrap_or(false);
                let ours_soon = k.ranged.map(|a| my.cd_attack[a as usize] <= 2).unwrap_or(false);
                if their_shot_away && ours_soon && d >= 2 && d < dist_now {
                    place += pb.press_bonus * (dist_now - d) as f64;
                }
            }
            // Within two tiles a shot lands the tick it is fired: be there only with the tempo.
            if d <= 2 && k.ranged.map(|a| en.cd_attack[a as usize] <= 1).unwrap_or(false) {
                place -= if can_step_next { 2.0 } else { 6.0 };
            }
            let en_stuck = en.cd_move >= 2 && en.cd_dash >= 2;
            if d <= 2 && en_stuck && k.ranged.map(|a| my.cd_attack[a as usize] <= 1).unwrap_or(false) {
                place += 5.0;
            }
        }

        // The ladder's staple: a step or a dash to our side and a repulsor in the same tick,
        // shoving us into a wall. If any movement the opponent has would do that to us on
        // this tile, the tile is exposed.
        if visible && pb.slam_risk > 0.0 && en_repulsor && *kind != 2 {
            let burst = k.repulsor.unwrap();
            for r in &replies {
                let mut after = s;
                let sum = e.step(&mut after, &turns(*mv, r.with_burst(burst)));
                sims += 1;
                if sum.slammed[me] {
                    place -= pb.slam_risk;
                    break;
                }
            }
        }

        for atk in &attacks {
            if *atk == Atk::Repulsor && chebyshev(*dest, en.pos) > 2 {
                continue; // a repulsor only reaches the tiles around us
            }
            if *atk == Atk::Frost {
                // An area is judged from the tile we end on: in range and in sight from there.
                let (_, range) = k.frost.unwrap();
                if chebyshev(*dest, en.pos) > range || !can_see(&e.rules, &e.map, *dest, en.pos) {
                    continue;
                }
            }
            let (mine, cost, bonus, note) = match atk {
                Atk::None => (*mv, 0.0, 0.0, goal_note),
                Atk::Ranged => (mv.with_attack(k.ranged.unwrap(), en.pos), pb.fire_cost, attack_prior(0), "sure shot"),
                Atk::Repulsor => (mv.with_burst(k.repulsor.unwrap()), pb.repulsor_cost, attack_prior(2), "repulsor"),
                Atk::Frost => {
                    let a = k.frost.unwrap().0;
                    let fuse = match e.rules.attacks[a as usize].kind {
                        victris_engine::rules::AttackKind::Area { fuse, .. } => fuse,
                        _ => 0,
                    };
                    // The bonus is for a burst thrown from where we stand or step. Paid on a
                    // dash as well, it had us dash after every opponent that dashed away
                    // (20 dashes a game in self-play against 7).
                    let dasher = pb.frost_hold_grace <= 0 || t.enemy_dashes > 0 || view.tick < pb.frost_hold_grace;
                    let timing = if en.cd_dash <= fuse {
                        if dasher { -pb.frost_wait_cost } else { 0.0 }
                    } else if *kind == 2 {
                        0.0
                    } else {
                        pb.frost_combo
                    };
                    (mv.with_attack(a, en.pos), pb.frost_cost, pb.frost_value + timing + attack_prior(1), "frostburst")
                }
            };
            if matrix {
                cands.push((mine, place - cost + bonus, note));
                // Standing still, a shot can also lead the opponent: aim where it could step.
                if pb.lead_shots && *atk == Atk::Ranged && *kind == 0 && en.state == FState::Idle && en.cd_move == 0 {
                    for d in 0..8u8 {
                        if !e.map.step_blocked(en.pos, d) {
                            let aim = add(en.pos, DIR_VEC[d as usize]);
                            if aim != *dest {
                                cands.push((mv.with_attack(k.ranged.unwrap(), aim), place - cost, "lead shot"));
                            }
                        }
                    }
                }
                continue;
            }
            // Worst and average over the opponent's movements, with it not attacking.
            let (mut worst, mut sum) = (f64::MAX, 0.0);
            for r in &replies {
                let v = outcome(e, &s, me, &turns(mine, *r), pb, &mut sims);
                worst = worst.min(v);
                sum += v;
            }
            let avg = sum / replies.len() as f64;
            // What it could do to us this tick if it guessed the tile we end on.
            let mut threat: f64 = 0.0;
            if *kind != 2 {
                for r in &replies {
                    if en_ranged {
                        let v = outcome(e, &s, me, &turns(mine, r.with_attack(k.ranged.unwrap(), *dest)), pb, &mut sims);
                        threat = threat.min(v - worst);
                    }
                    if en_repulsor && chebyshev(*dest, en.pos) <= 2 {
                        let v = outcome(e, &s, me, &turns(mine, r.with_burst(k.repulsor.unwrap())), pb, &mut sims);
                        threat = threat.min(v - worst);
                    }
                }
            }
            let score = worst + pb.average_weight * (avg - worst) + pb.threat_weight * threat + place - cost + bonus + noise();
            if best.map(|(b, _, _)| score > b).unwrap_or(true) {
                best = Some((score, mine, note));
            }
        }
    }
    if matrix && !cands.is_empty() {
        // The opponent's options: every movement we believe it has, alone or with an
        // attack; and, standing still, a shot at each tile we could end on.
        let mut theirs: Vec<(RawTurn, f64)> = Vec::new(); // (turn, what it costs them)
        let en_frost = k.frost.filter(|(a, range)| en.state == FState::Idle && en.cd_attack[*a as usize] == 0 && dist_now <= *range);
        for r in &replies {
            let moved = if matches!(r.dash, victris_engine::turn::DirIn::Dir(_)) { pb.their_dash_cost } else { 0.0 };
            theirs.push((*r, moved));
            if en_ranged && (pb.model_attacks || pb.model_shots) {
                theirs.push((r.with_attack(k.ranged.unwrap(), my.pos), moved + pb.fire_cost));
            }
            if en_repulsor && (pb.model_attacks || pb.model_repulsor) && dist_now <= 3 {
                theirs.push((r.with_burst(k.repulsor.unwrap()), moved + pb.repulsor_cost));
            }
        }
        if en_ranged && pb.model_attacks {
            for (_, dest, kind) in &moves {
                if *kind == 1 {
                    theirs.push((RawTurn::IDLE.with_attack(k.ranged.unwrap(), *dest), pb.fire_cost));
                }
            }
        }
        if let Some((a, _)) = en_frost.filter(|_| pb.model_attacks) {
            theirs.push((RawTurn::IDLE.with_attack(a, my.pos), pb.frost_cost - pb.frost_value));
        }
        let (rows, cols) = (cands.len(), theirs.len());
        let mut payoff = vec![0.0f64; rows * cols];
        for (m, (mine, merit, _)) in cands.iter().enumerate() {
            for (c, (reply, their_cost)) in theirs.iter().enumerate() {
                payoff[m * cols + c] = cell_value(e, &s, me, &turns(*mine, *reply), pb, &mut sims) + merit + their_cost;
            }
        }
        let (mut mix, mut their_mix, mut value) = solve_matrix(&payoff, rows, cols, 300);
        let mut final_rows: Vec<usize> = (0..rows).collect();
        let mut final_payoff: Vec<f64> = payoff.clone();
        // Deepening: the turns the first solve likes best are played out one tick further,
        // with the next tick itself solved as a game, and the choice is made among them.
        if pb.deepen > 0 && dist_now <= pb.deep_range && rows > 1 {
            let mut order: Vec<usize> = (0..rows).collect();
            let row_mean = |m: usize| payoff[m * cols..(m + 1) * cols].iter().sum::<f64>() / cols as f64;
            order.sort_by(|a, b| (mix[*b], row_mean(*b)).partial_cmp(&(mix[*a], row_mean(*a))).unwrap());
            order.truncate(pb.deepen);
            // One of our turns played a tick further against every reply, the replies
            // shared out over the search threads. `depth` counts ticks after the first.
            // The hard stop is checked before every cell: past it, a cell keeps the value the
            // one-tick solve gave it. A busy machine costs lookahead, never a missed tick.
            let hard_stop = started + std::time::Duration::from_millis(pb.hard_ms.max(1));
            let payoff = &payoff;
            let deepen_row = |m: usize, depth: u32, deadline: Option<Instant>, out: &mut [f64]| -> u32 {
                let (mine, merit, _) = cands[m];
                let threads = pb.threads.clamp(1, 16).min(cols.max(1));
                let chunk = cols.div_ceil(threads);
                let mut total = 0u32;
                std::thread::scope(|scope| {
                    let handles: Vec<_> = out
                        .chunks_mut(chunk)
                        .enumerate()
                        .map(|(i, part)| {
                            let theirs = &theirs;
                            let k = &k;
                            scope.spawn(move || {
                                let mut n = 0u32;
                                for (j, slot) in part.iter_mut().enumerate() {
                                    if Instant::now() >= hard_stop {
                                        *slot = payoff[m * cols + i * chunk + j];
                                        continue;
                                    }
                                    let (reply, their_cost) = theirs[i * chunk + j];
                                    let (v1, s1) = tick_value(e, &s, me, &turns(mine, reply), pb, 0, false, &mut n);
                                    let later = if s1.result.is_none() { subgame_value(e, &s1, me, pb, k, depth, deadline, &mut n) } else { 0.0 };
                                    *slot = v1 + later + merit + their_cost;
                                }
                                n
                            })
                        })
                        .collect();
                    for h in handles {
                        total += h.join().unwrap_or(0);
                    }
                });
                total
            };
            let mut deep = vec![0.0f64; order.len() * cols];
            // Rows not started before the hard stop are dropped from the choice.
            let mut reached = 0;
            for (i, &m) in order.iter().enumerate() {
                if i > 0 && Instant::now() >= hard_stop {
                    break;
                }
                sims += deepen_row(m, 1, None, &mut deep[i * cols..(i + 1) * cols]);
                reached = i + 1;
            }
            order.truncate(reached);
            deep.truncate(reached * cols);
            let (mut deep_mix, mut deep_their, mut deep_value) = solve_matrix(&deep, order.len(), cols, 300);
            // With time left, the turns still in contention get a third tick, best first,
            // until the clock runs out. Rows are replaced whole, so a row is never half deep.
            if pb.depth >= 3 {
                let deadline = if pb.think_ms > 0 { Some(started + std::time::Duration::from_millis(t.think_cap_ms(pb.think_ms))) } else { None };
                let mut by_weight: Vec<usize> = (0..order.len()).collect();
                by_weight.sort_by(|a, b| deep_mix[*b].partial_cmp(&deep_mix[*a]).unwrap());
                let mut row = vec![0.0f64; cols];
                let mut done = 0;
                for &i in by_weight.iter().take(pb.deep3_rows) {
                    if deadline.map(|d| Instant::now() >= d).unwrap_or(false) {
                        break;
                    }
                    sims += deepen_row(order[i], pb.depth - 1, deadline, &mut row);
                    if deadline.map(|d| Instant::now() >= d).unwrap_or(false) {
                        break; // a row cut short by the clock is not trusted
                    }
                    deep[i * cols..(i + 1) * cols].copy_from_slice(&row);
                    done += 1;
                }
                if done > 0 {
                    let solved = solve_matrix(&deep, order.len(), cols, 300);
                    deep_mix = solved.0;
                    deep_their = solved.1;
                    deep_value = solved.2;
                }
            }
            mix = vec![0.0; rows];
            for (i, &m) in order.iter().enumerate() {
                mix[m] = deep_mix[i];
            }
            value = deep_value;
            their_mix = deep_their;
            final_rows = order.clone();
            final_payoff = deep.clone();
        }
        // Real opponents are not perfect dodgers. With `prior_weight` on, each of our turns
        // is valued partly against the solved opponent and partly against a plain one that
        // stands still half the time and otherwise steps at random, and the best is played.
        let mut prior_pick: Option<usize> = None;
        if pb.prior_weight > 0.0 && !final_rows.is_empty() {
            let plain = |t: &RawTurn| t.attack == victris_engine::turn::AttackIn::None && t.dash == victris_engine::turn::DirIn::None;
            let steps = theirs.iter().filter(|(t, _)| plain(t) && t.mv != victris_engine::turn::DirIn::None).count();
            let prior: Vec<f64> = if pb.prior_model {
                let columns: Vec<RawTurn> = theirs.iter().map(|(t, _)| *t).collect();
                oppmodel::prior(e, &columns, &en, &my, &k)
            } else {
                theirs
                    .iter()
                    .map(|(t, _)| {
                        if !plain(t) {
                            0.0
                        } else if t.mv == victris_engine::turn::DirIn::None {
                            if steps == 0 { 1.0 } else { pb.prior_hold }
                        } else {
                            (1.0 - pb.prior_hold) / steps as f64
                        }
                    })
                    .collect()
            };
            let mut best = f64::MIN;
            for (i, &m) in final_rows.iter().enumerate() {
                let row = &final_payoff[i * cols..(i + 1) * cols];
                let solved: f64 = row.iter().zip(&their_mix).map(|(v, p)| v * p).sum();
                let naive: f64 = row.iter().zip(&prior).map(|(v, p)| v * p).sum();
                let blended = (1.0 - pb.prior_weight) * solved + pb.prior_weight * naive;
                if blended > best {
                    best = blended;
                    prior_pick = Some(m);
                }
            }
            value = best;
        }
        // Play from the mixed strategy, ignoring the tail regret matching leaves behind.
        let top = mix.iter().cloned().fold(0.0, f64::max);
        mix.iter_mut().for_each(|p| {
            if *p < 0.05_f64.min(top) {
                *p = 0.0
            }
        });
        let total: f64 = mix.iter().sum();
        let mut roll = noise() / 0.05 * total;
        let mut pick = rows - 1;
        if pb.sample {
            for (m, p) in mix.iter().enumerate() {
                if roll < *p {
                    pick = m;
                    break;
                }
                roll -= p;
            }
        } else {
            pick = (0..rows).max_by(|a, b| mix[*a].partial_cmp(&mix[*b]).unwrap()).unwrap_or(0);
        }
        if let Some(m) = prior_pick {
            pick = m;
        }
        // The plan search chooses among the turns the game solve rates within
        // `plan_margin` hp of its best: safe by the solve, then best by the plan.
        if pb.plan_depth >= 2 && !final_rows.is_empty() && started.elapsed().as_millis() < pb.hard_ms as u128 {
            let solved_value = |i: usize| -> f64 {
                final_payoff[i * cols..(i + 1) * cols].iter().zip(&their_mix).map(|(v, p)| v * p).sum()
            };
            let values: Vec<f64> = (0..final_rows.len()).map(solved_value).collect();
            let top = values.iter().cloned().fold(f64::MIN, f64::max);
            let mut best_plan = f64::MIN;
            for (i, &m) in final_rows.iter().enumerate() {
                if values[i] < top - pb.plan_margin {
                    continue;
                }
                let (mine, merit, _) = cands[m];
                let v = plan_value(e, &s, me, mine, pb, &k, &mut sims) + merit + pb.plan_solve_weight * values[i];
                if v > best_plan {
                    best_plan = v;
                    pick = m;
                }
            }
        }
        return Decision { turn: cands[pick].0, sims, score: value, note: cands[pick].2 };
    }
    match best {
        Some((score, turn, note)) => Decision { turn, sims, score, note },
        None => idle,
    }
}

/// A learned turn model by file path, loaded once and kept for the life of the process.
fn turn_model(path: &str) -> Option<&'static [f32; victris_engine::turnfeat::TF]> {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    static MODELS: OnceLock<Mutex<HashMap<String, Option<&'static [f32; victris_engine::turnfeat::TF]>>>> = OnceLock::new();
    let mut m = MODELS.get_or_init(|| Mutex::new(HashMap::new())).lock().ok()?;
    *m.entry(path.to_string()).or_insert_with(|| {
        let tm = victris_engine::turnfeat::TurnModel::load(std::path::Path::new(path))?;
        let mut a = [0.0f32; victris_engine::turnfeat::TF];
        a.copy_from_slice(&tm.w);
        Some(Box::leak(Box::new(a)))
    })
}

/// A raw-board judgment by file path, loaded once (None if the file is missing or does not fit).
fn raw_net(path: &str) -> Option<&'static victris_engine::rawnet::RawNet> {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    static NETS: OnceLock<Mutex<HashMap<String, Option<&'static victris_engine::rawnet::RawNet>>>> = OnceLock::new();
    let mut m = NETS.get_or_init(|| Mutex::new(HashMap::new())).lock().ok()?;
    *m.entry(path.to_string()).or_insert_with(|| victris_engine::rawnet::RawNet::load(std::path::Path::new(path)).map(|n| &*Box::leak(Box::new(n))))
}

/// The learned search's network at `path`, read once and kept (`None` when there is none).
fn pv_net(path: &str) -> Option<&'static victris_engine::pvnet::PvNet> {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    static NETS: OnceLock<Mutex<HashMap<String, Option<&'static victris_engine::pvnet::PvNet>>>> = OnceLock::new();
    let mut m = NETS.get_or_init(|| Mutex::new(HashMap::new())).lock().ok()?;
    *m.entry(path.to_string()).or_insert_with(|| victris_engine::pvnet::PvNet::load(std::path::Path::new(path)).map(|n| &*Box::leak(Box::new(n))))
}

/// `tree_pv_wander`: on a tick where the turn is to be drawn, which of the turns with these
/// shares of the visits; `None` on every other tick and always when the switch is off.
/// `tree_pv_model_dir`: the opponent's turn shares from its own network.
fn pv_model(search: &mut victris_engine::pvsearch::Search<'_>, pb: &Playbook, map: &str, me: usize) {
    if !pb.tree_pv_model_dir.is_empty() {
        if let Some(net) = pv_net(&format!("{}/{}.json", pb.tree_pv_model_dir, map)) {
            search.model_opponent(net, 1 - me);
        }
    }
}

/// The dice of one fighter for one tick's draws (`tree_pv_wander`, `tree_pv_roam`): numbers from
/// 0 to 1 that depend on the game's seed, the tick, the playbook's draw seed, the fighter's seat
/// and `salt` (one for each use), and on nothing else, so a game replays exactly.
///
/// Every part is stirred in through a full 64-bit mix, so two fighters' dice have nothing to do
/// with each other. They used to: the state was seed * (2 tick + 1) ^ (draw seed + seat) * K
/// and two xorshift steps, which leaves the dice of two keys as far apart as one bit still
/// tied together. Measured over 200 games' first 12 ticks with the draw seeds 1 and 2 that the
/// lesson and scoring games use: the two fighters' draws correlated +0.59 with the seats as
/// given and were the very same numbers with the seats swapped (draw seed + seat is 3 for
/// both), so in half of all games both fighters drew their turns on the same ticks and set
/// out on their walks together, for the same pad (found 2026-12-17 in the walk log: both
/// starting for [10, 12] at tick 77). Keying by seed * 2 + seat alone turned that into -0.90
/// and -0.53.
///
/// The tie did not move scores: the same 200 games (columns-21, 3,200 lines, a from-blank net
/// against the live net) gave 66.0% on the old dice, 65.2% keyed by seed * 2 + seat, 63.7% on
/// these and 66.0% with no draws at all.
struct PvDice(u64);

impl PvDice {
    fn new(seed: i64, tick: i32, pb: &Playbook, me: usize, salt: u64) -> PvDice {
        let mix = |z: u64| PvDice(z).roll();
        PvDice(mix(mix(mix(seed as u64 ^ salt) ^ tick as u64) ^ pb.tree_pv_wander_seed) ^ me as u64)
    }

    /// splitmix64
    fn roll(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn next(&mut self) -> f64 {
        (self.roll() >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// `tree_pv_snipe`: the forced dash shot of this tick, if there is one: the opponent cannot step
/// (its move is on cooldown), stands 3 to 6 tiles off, this fighter's dash and ranged attack are
/// ready, and a dash in one of the 8 directions with a ranged shot at the opponent's tile takes hp
/// off an opponent that stands still, in this very tick. Of several such dashes: the one the
/// search gave the most lines (the first when it offered none of them).
fn pv_snipe(t: &Tracker, pb: &Playbook, s: &State, offered: &[(RawTurn, f32, f32)]) -> Option<RawTurn> {
    let e = &t.engine;
    let (me, ot) = (t.me, 1 - t.me);
    let (f, o) = (&s.fighters[me], &s.fighters[ot]);
    let shot = e.rules.attacks.iter().position(|k| matches!(k.kind, AttackKind::Projectile { .. }))?;
    let far = chebyshev(f.pos, o.pos);
    if o.cd_move <= 0 || f.cd_dash > 0 || f.cd_attack[shot] > 0 || !(3..=6).contains(&far) || f.hp <= 0 || o.hp <= 0 {
        return None;
    }
    let mut dice = PvDice::new(t.seed, s.tick, pb, me, 0xbb67_ae85_84ca_a73b);
    if dice.next() >= pb.tree_pv_snipe {
        return None;
    }
    let mut ev = Vec::new();
    let mut base = *s;
    e.step_events(&mut base, &[RawTurn::IDLE; 2], &mut ev);
    let mut best: Option<(RawTurn, f32)> = None;
    for dir in 0..8u8 {
        let turn = RawTurn::dash(dir).with_attack(shot as u8, o.pos);
        let mut both = [RawTurn::IDLE; 2];
        both[me] = turn;
        let mut s1 = *s;
        e.step_events(&mut s1, &both, &mut ev);
        if s1.fighters[ot].hp >= base.fighters[ot].hp || s1.fighters[me].hp < base.fighters[me].hp {
            continue;
        }
        if chebyshev(s1.fighters[me].pos, s1.fighters[ot].pos) < pb.tree_pv_snipe_gap {
            continue;
        }
        let lines = offered.iter().find(|a| a.0 == turn).map(|a| a.1).unwrap_or(0.0);
        if best.is_none_or(|b| lines > b.1) {
            best = Some((turn, lines));
        }
    }
    best.map(|b| b.0)
}

/// `tree_pv_roam`: on a tick with the opponent out of sight (with `tree_pv_roam_seen`: on any
/// tick the learned search decides; `seen` says the opponent is in sight), which of the
/// offered turns the fighter sends for the walk it is on (or sets out on this tick); `None`
/// when it is on none.
/// `believed` is the tile it takes the opponent to stand on.
fn pv_roam(t: &Tracker, pb: &Playbook, s: &State, believed: victris_engine::P, seen: bool, offered: &[(RawTurn, f32, f32)]) -> Option<usize> {
    if pb.tree_pv_roam <= 0.0 || offered.is_empty() {
        return None;
    }
    let e = &t.engine;
    let (me, key) = (t.me, (t.seed, t.me));
    let pos = s.fighters[me].pos;
    let mut dice = PvDice::new(t.seed, s.tick, pb, me, 0x6a09_e667_f3bc_c909);
    let mut next = || dice.next();
    let powered = s.fighters[me].power_until != victris_engine::state::NO_BUFF && s.fighters[me].power_until > s.tick;
    let was = PV_ROAM.with(|r| r.borrow().get(&key).copied()).filter(|w| w.0 + 1 == s.tick);
    let timed = pb.tree_pv_roam_timed;
    // `tree_pv_roam_timed`: standing on the pad's tile before the pad is there, it waits
    let waits = |goal: victris_engine::P| timed && e.map.pads.iter().position(|pd| pd.pos == goal).is_some_and(|i| !s.pads[i].available);
    // powered, or standing on a power pad that is out (it has it this tick): no more power pads
    let has_power = powered || e.map.pads.iter().enumerate().any(|(i, pd)| pd.kind == PadKind::Power && pd.pos == pos && s.pads[i].available);
    // `tree_pv_roam_timed`: a walk to a power pad ends once the fighter has the power
    let wanted = |goal: victris_engine::P| !(timed && has_power && e.map.pads.iter().any(|pd| pd.kind == PadKind::Power && pd.pos == goal));
    let (goal, left, hunt) = match was {
        // on a walk at the opponent: to where it is believed to stand now. Such a walk is for
        // finding an opponent that is out of sight: it ends when the opponent is seen, and none
        // is set out on in sight (there the search has the fight in front of it; forced walks at
        // a seen opponent cut arena-21 lesson games from about 345 ticks to 150, 8 to 12 games
        // each way, so most never reached the pads' second round at tick 220).
        Some(w) if w.3 && w.2 > 0 && believed != pos && !seen => (believed, w.2, true),
        Some(w) if !w.3 && w.2 > 0 && (w.1 != pos || waits(w.1)) && wanted(w.1) => (w.1, w.2, false),
        // arrived on a pad and powered: on to the opponent
        Some(w) if !timed && !w.3 && w.1 == pos && powered && believed != pos && !seen => (believed, 30, true),
        _ if timed => {
            PV_ROAM.with(|r| r.borrow_mut().remove(&key));
            let hurt = e.rules.max_hp - s.fighters[me].hp >= 20;
            let step = e.rules.move_cooldown.max(1);
            // the pad it can have soonest (the nearer of two as soon), of those not out yet and
            // inside the zone: (ticks until it can have it, steps to it, its tile, ticks until
            // the pad is back)
            let soonest = e
                .map
                .pads
                .iter()
                .enumerate()
                .filter(|(i, pd)| !s.pads[*i].available && pb.tree_pv_roam_pads.is_none_or(|k| k == pd.kind) && chebyshev(pd.pos, e.map.center) <= s.zone_radius)
                .filter(|(_, pd)| if pd.kind == PadKind::Health { hurt } else { !has_power })
                .filter_map(|(i, pd)| {
                    let steps = victris_engine::strategy::path(e, pd.pos, pos);
                    let back = (s.pads[i].respawn_tick - s.tick).max(0);
                    (steps <= pb.tree_pv_roam_reach).then_some((back.max(step * steps), steps, pd.pos, back))
                })
                .min_by_key(|c| (c.0, c.1));
            let Some((ticks, steps, goal, back)) = soonest else { return None };
            // not yet time to set out: it would only stand there waiting
            if back > step * steps + pb.tree_pv_roam_early || next() >= pb.tree_pv_roam {
                return None;
            }
            (goal, ticks + 4, false)
        }
        _ => {
            PV_ROAM.with(|r| r.borrow_mut().remove(&key));
            if s.tick < 12 || next() >= pb.tree_pv_roam {
                return None;
            }
            let pads = &e.map.pads;
            if powered || pads.is_empty() || next() < 0.5 {
                if seen {
                    return None;
                }
                (believed, 30, true)
            } else {
                (pads[((next() * pads.len() as f64) as usize).min(pads.len() - 1)].pos, 30, false)
            }
        }
    };
    // where each offered turn's step ends (a dash is left to the search: not part of a walk)
    let after = |turn: &RawTurn| match turn.mv {
        victris_engine::turn::DirIn::Dir(d) if !e.map.step_blocked(pos, d) => victris_engine::geom::add(pos, victris_engine::geom::DIR_VEC[d as usize]),
        _ => pos,
    };
    let plain = |turn: &RawTurn| matches!(turn.dash, victris_engine::turn::DirIn::None);
    let pick = offered
        .iter()
        .enumerate()
        .filter(|(_, a)| plain(&a.0))
        .min_by(|a, b| {
            let (da, db) = (victris_engine::strategy::path(e, goal, after(&a.1 .0)), victris_engine::strategy::path(e, goal, after(&b.1 .0)));
            da.cmp(&db).then(b.1 .1.partial_cmp(&a.1 .1).unwrap_or(std::cmp::Ordering::Equal))
        })
        .map(|(i, _)| i)?;
    PV_ROAM.with(|r| r.borrow_mut().insert(key, (s.tick, goal, left - 1, hunt)));
    // ARENA_ROAM=1: a line for every tick of a walk, to see what the walks do
    if std::env::var_os("ARENA_ROAM").is_some() {
        eprintln!("roam seed {} tick {} fighter {} at {:?} goal {:?}{} left {} steps to go {} -> {} of {} turns offered", t.seed, s.tick, me, pos, goal, if hunt { " (the other)" } else if powered { " powered" } else { "" }, left, victris_engine::strategy::path(e, goal, pos), victris_engine::strategy::path(e, goal, after(&offered[pick].0)), offered.len());
    }
    Some(pick)
}

fn pv_wander(t: &Tracker, pb: &Playbook, tick: i32, shares: &[f32]) -> Option<usize> {
    if pb.tree_pv_wander <= 0.0 {
        return None;
    }
    let mut dice = PvDice::new(t.seed, tick, pb, t.me, 0x2545_f491_4f6c_dd1d);
    let mut next = || dice.next();
    if tick >= 12 && next() >= pb.tree_pv_wander {
        return None;
    }
    let total: f32 = shares.iter().sum();
    if total <= 0.0 {
        return None;
    }
    let mut at = next() as f32 * total;
    for (i, w) in shares.iter().enumerate() {
        at -= w;
        if at < 0.0 {
            return Some(i);
        }
    }
    None
}

/// `tree_pv_plan`: the decision on a tick with the opponent out of sight and nothing known of
/// where it went: the first step of the best walk. A walk goes to one tile by the shortest
/// way and waits there; it is played out on the engine for `tree_pv_plan` ticks against each
/// place the opponent may stand (standing still there: nothing is known of how it moves), and
/// scored by the network's value of the position it has led to at the end (and, at half the
/// weight, halfway), averaged over the places.
fn pv_plan_decide(t: &Tracker, pb: &Playbook, net: &'static victris_engine::pvnet::PvNet, s: &State) -> Option<Decision> {
    let e = &t.engine;
    let me = t.me;
    let mine = s.fighters[me];
    if !mine.alive || mine.state != FState::Idle || mine.cd_move > 0 {
        // no step can be taken this tick: nothing to choose
        return Some(Decision { turn: RawTurn::IDLE, sims: 0, score: 0.0, note: "pv-plan" });
    }
    let horizon = pb.tree_pv_plan.clamp(6, 60) as i32;
    let ghost = s.fighters[1 - me];
    let (w, h) = (e.map.w, e.map.h);
    // where the opponent may stand: the tracker's standing guess, and tiles spread over the
    // ones it can still be on (the same ones from tick to tick while they stay possible)
    let open = |p: P| !e.map.is_wall(p) && p != mine.pos && !can_see(&e.rules, &e.map, mine.pos, p) && t.possible.get((p[1] * w + p[0]) as usize).copied().unwrap_or(false);
    let mut places: Vec<P> = Vec::new();
    if open(ghost.pos) {
        places.push(ghost.pos);
    }
    let want = pb.tree_pv_plan_places.clamp(1, 16) as usize;
    let cands: Vec<P> = (0..w * h).map(|i| [i % w, i / w]).filter(|p| open(*p)).collect();
    while places.len() < want && places.len() < cands.len().max(1) {
        // the possible tile furthest (by walking) from the places already taken
        let next = cands.iter().filter(|c| !places.contains(c)).max_by_key(|c| places.iter().map(|p| victris_engine::strategy::path(e, *p, **c)).min().unwrap_or(0));
        match next {
            Some(c) => places.push(*c),
            None => break,
        }
    }
    if places.is_empty() {
        places.push(ghost.pos);
    }
    // the walks: to every tile within reach (a step every `move_cooldown` ticks)
    let period = e.rules.move_cooldown.max(1);
    let reach = horizon / period;
    let value = |st: &State| -> f32 {
        match victris_engine::pvsearch::outcome(st) {
            Some(v) => if me == 0 { v } else { -v },
            None => { let v = net.eval(e, st).v0; if me == 0 { v } else { -v } }
        }
    };
    let toward = |from: P, dest: P| -> Option<u8> {
        let now = victris_engine::strategy::path(e, dest, from);
        (0..8u8).filter(|d| !e.map.step_blocked(from, *d)).map(|d| (victris_engine::strategy::path(e, dest, add(from, DIR_VEC[d as usize])), d)).filter(|x| x.0 < now).min().map(|x| x.1)
    };
    let mut best: Option<(f32, RawTurn, P)> = None;
    let mut tried = 0u32;
    let mut stay = 0.0f32;
    // the best walk that starts with each first turn
    let mut by_first: Vec<(RawTurn, f32)> = Vec::new();
    for i in 0..w * h {
        let dest = [i % w, i / w];
        if e.map.is_wall(dest) || victris_engine::strategy::path(e, dest, mine.pos) > reach {
            continue;
        }
        let first = if dest == mine.pos { RawTurn::IDLE } else { match toward(mine.pos, dest) { Some(d) => RawTurn::step(d), None => continue } };
        let mut score = 0.0f32;
        for place in places.iter() {
            let mut st = *s;
            st.fighters[1 - me] = victris_engine::state::Fighter { pos: *place, ..ghost };
            let (mut sum, mut n) = (0.0f32, 0u32);
            for k in 0..horizon {
                if st.result.is_some() {
                    break;
                }
                let f = st.fighters[me];
                let mut turns = [RawTurn::IDLE; 2];
                if f.pos != dest && f.alive && f.state == FState::Idle && f.cd_move == 0 {
                    if let Some(d) = toward(f.pos, dest) {
                        turns[me] = RawTurn::step(d);
                    }
                }
                e.step(&mut st, &turns);
                // the walk is worth the position it leads to: the one at the end counts twice, the one halfway once
                if k + 1 == horizon / 2 && st.result.is_none() {
                    sum += value(&st);
                    n += 1;
                }
                if k + 1 == horizon || st.result.is_some() {
                    sum += 2.0 * value(&st);
                    n += 2;
                }
            }
            score += sum / n.max(1) as f32;
        }
        score /= places.len() as f32;
        tried += 1;
        if dest == mine.pos {
            stay = score;
        }
        match by_first.iter_mut().find(|b| b.0 == first) {
            Some(b) => b.1 = b.1.max(score),
            None => by_first.push((first, score)),
        }
        if best.map(|b| score > b.0).unwrap_or(true) {
            best = Some((score, first, dest));
        }
    }
    let (score, turn, _dest) = best?;
    // a walk has to beat standing still by more than the noise of the figures to be taken
    let turn = if score - stay < 0.002 { RawTurn::IDLE } else { turn };
    PV_PLAN_STATS[0].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    PV_PLAN_STATS[1].fetch_add((turn != RawTurn::IDLE) as u64, std::sync::atomic::Ordering::Relaxed);
    PV_PLAN_STATS[2].fetch_add(tried as u64, std::sync::atomic::Ordering::Relaxed);
    // what is shown of this decision (and what fog self-play learns from it): each first turn
    // with a share that falls off with how far its best walk is behind the best of all
    let mut acts: [Vec<(RawTurn, u32, f64)>; 2] = [Vec::new(), Vec::new()];
    acts[me] = by_first.iter().map(|b| (b.0, (1000.0 * ((b.1 - score) / 0.02).exp()).round() as u32, b.1 as f64)).collect();
    LAST_ROOT.with(|l| *l.borrow_mut() = Some(RootSeen { root: *s, acts, value: if me == 0 { score as f64 } else { -score as f64 }, sims: tried, reused: 0, weighed: Vec::new(), mixed: None, earned: Default::default() }));
    Some(Decision { turn, sims: tried, score: score as f64, note: "pv-plan" })
}

/// What the strategy layer asks of the root of a search from `s` (`PvConfig::root_gos`, `root_price`, `root_with`).
fn root_of(t: &Tracker, pb: &Playbook, s: &State) -> victris_engine::pvsearch::PvConfig {
    let mut c = victris_engine::pvsearch::PvConfig::default();
    if let Some(r) = crate::strategy::root(t, pb, s) {
        (c.root_gos[t.me], c.root_price[t.me], c.root_with[t.me]) = (r.gos, r.price, r.with);
    }
    c
}

/// The playbook's setups as the search takes them, None when they are off or there are none for the map.
fn tactics(pb: &Playbook, e: &Engine) -> Option<victris_engine::pvsearch::Tactics> {
    let book = (pb.setup_value > 0.0 || pb.setup_share > 0.0).then(|| setup_book(pb, e)).flatten();
    book.map(|book| victris_engine::pvsearch::Tactics { book, value: pb.setup_value as f32, share: pb.setup_share as f32 })
}

/// The playbook's setups for the map of `e`, read once and kept (`None` when there are none).
pub(crate) fn setup_book(pb: &Playbook, e: &Engine) -> Option<&'static victris_engine::setupbook::Book> {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    static BOOKS: OnceLock<Mutex<HashMap<String, Option<&'static victris_engine::setupbook::Book>>>> = OnceLock::new();
    if pb.setups.is_empty() {
        return None;
    }
    let path = format!("{}/{}.jsonl", pb.setups, e.map.name);
    let mut m = BOOKS.get_or_init(Default::default).lock().ok()?;
    *m.entry(path.clone()).or_insert_with(|| {
        let (book, refused) = victris_engine::setupbook::Book::read(e, &std::fs::read_to_string(&path).ok()?);
        eprintln!("setups: {} lines of {path}, {} not used {:?}", book.lines, refused.len(), refused.first());
        Some(Box::leak(Box::new(book)))
    })
}

fn allowed(gos: victris_engine::stayout::Gos, t: &RawTurn) -> bool {
    gos == 0 || gos >> victris_engine::stayout::go_of(t) & 1 != 0
}

/// The turn the learned search plays from its root in sight, and what it is worth: the one most lines
/// took, or the one a lesson game's settings put in its place.
fn pv_turn(t: &Tracker, pb: &Playbook, s: &State, root: &[Vec<(RawTurn, u32, f32)>; 2], mixed: Option<&victris_engine::mixturn::Mixed>) -> Option<(RawTurn, f32)> {
    let me = t.me;
    let gos = crate::strategy::root(t, pb, s).map_or(0, |r| r.gos);
    // (a kept tree has lines on moves this turn is held back from)
    let (mut turn, _, mut q) = root[me].iter().max_by_key(|a| (allowed(gos, &a.0), a.1)).copied()?;
    if let Some(i) = mixed.filter(|m| m.shares.len() > 1).and_then(|m| m.draw(PvDice::new(t.seed, s.tick, pb, me, 0x6d69_7874_7572_6e73).next() as f32)).filter(|&i| allowed(gos, &root[me][i].0)) {
        PV_MIX_STATS[0].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        PV_MIX_STATS[1].fetch_add((root[me][i].0 != turn) as u64, std::sync::atomic::Ordering::Relaxed);
        (turn, q) = (root[me][i].0, root[me][i].2);
    }
    if let Some(i) = pv_wander(t, pb, s.tick, &root[me].iter().map(|a| a.1 as f32).collect::<Vec<_>>()) {
        (turn, q) = (root[me][i].0, root[me][i].2);
    }
    // `tree_pv_roam_seen`: a lesson game's forced walk, in sight too (the opponent's own tile
    // stands in for the believed one)
    if pb.tree_pv_roam_seen {
        let offered: Vec<(RawTurn, f32, f32)> = root[me].iter().map(|a| (a.0, a.1 as f32, a.2)).collect();
        if let Some(i) = pv_roam(t, pb, s, s.fighters[1 - me].pos, true, &offered) {
            (turn, q) = (root[me][i].0, root[me][i].2);
        }
    }
    // `tree_pv_snipe`: a lesson game's forced dash shot
    if pb.tree_pv_snipe > 0.0 {
        let offered: Vec<(RawTurn, f32, f32)> = root[me].iter().map(|a| (a.0, a.1 as f32, a.2)).collect();
        if let Some(forced) = pv_snipe(t, pb, s, &offered) {
            turn = forced;
        }
    }
    if let Some(start) = crate::strategy::starts(t, pb, s, PvDice::new(t.seed, s.tick, pb, me, 0x5a17_93c4_e6b2_0d8f).next()) {
        q = root[me].iter().find(|a| a.0 == start && a.1 > 0).map_or(q, |a| a.2);
        turn = start;
    }
    crate::strategy::trace(t, pb, s, &turn, &root[me]);
    if let Some(i) = crate::dark::seen_closed(t, pb, s, &root[me], &turn) {
        (turn, q) = (root[me][i].0, root[me][i].2);
    }
    if let Some(start) = crate::dark::taken(t, pb, s, PvDice::new(t.seed, s.tick, pb, me, 0x3c91_57e2_b08d_64a7).next()) {
        q = root[me].iter().find(|a| a.0 == start && a.1 > 0).map_or(q, |a| a.2);
        turn = start;
    }
    if pb.sure_push > 0 {
        if let Some(push) = victris_engine::searcher::sure_push(&t.engine, s, me, &turn, pb.sure_push, pb.sure_push_dash) {
            // (worth what the search made of it, where it looked at it at all)
            q = root[me].iter().find(|a| a.0 == push && a.1 > 0).map_or(q, |a| a.2);
            turn = push;
        }
    }
    Some((turn, q))
}

/// How much hangs on this move beside another bot's, for `tree_pv_flow_turns`: up to 100 for an opponent in sight and near, up to
/// 50 for being even or behind on hp (nothing from 20 ahead). The first two rules of the router for the processor's cores (Mike, 2026-12-22).
fn stake(t: &Tracker, s: &State) -> u16 {
    let [us, them] = [&s.fighters[t.me], &s.fighters[1 - t.me]];
    let near = if t.enemy_visible {
        match chebyshev(us.pos, them.pos) {
            0..=3 => 100,
            4..=6 => 60,
            _ => 40,
        }
    } else if t.enemy_last_seen.is_some_and(|(tick, _)| s.tick - tick <= 5) {
        25
    } else {
        0
    };
    near + (50 - (us.hp as i32 - them.hp as i32).clamp(0, 20) * 5 / 2) as u16
}

/// Lines from `root` on one thread until `by`, the clock looked at before each of them; the first 2 are played whatever
/// it says, and up to 500 in 3 ms more, for a search that begins with no time left. Returns how many. (In blocks of 500
/// with a look at the clock after each, a block of the first moves of a bot just started took a second.)
fn lines_by(search: &mut victris_engine::pvsearch::Search<'_>, root: &State, by: Instant) -> u32 {
    let least = by.max(Instant::now() + std::time::Duration::from_millis(3));
    search.iterate(root, 2);
    let lines = 2 + search.iterate_threads(root, 498, 1, Some(least));
    lines + if lines == 500 { search.iterate_threads(root, u32::MAX, 1, Some(by)) } else { 0 }
}

/// The damage fighter `x` took from the other in these events: all that the other is told of it when it cannot see it.
fn hits_on(events: &[victris_engine::events::Event], x: usize) -> i32 {
    use victris_engine::events::Event;
    let no = x as u8 + 1;
    events.iter().map(|v| match v {
        Event::Hit { target, damage, .. } | Event::WallSlam { target, damage, .. } if *target == no => *damage,
        Event::Collision { damage, .. } => *damage,
        _ => 0,
    }).sum()
}

/// The learned search's decision on a tick with the opponent out of sight (`tree_pv_fog_ticks`).
///
/// A guess is the position with the opponent's fighter set down somewhere it could be. The
/// guesses for this tick come from the last tick's: each of those, played on with the turn we
/// sent and with each turn its own search expected of the opponent (attacks left out: a shot
/// from hiding would show up as a shot), gives a place the opponent would now stand, weighted
/// by the guess's weight times the turn's share of the visits. On the first hidden tick the one
/// "guess" is the last position in sight and the expectation is the kept tree's. Places we
/// would be seeing from where we stand are dropped, since we see nothing; so are places the
/// tracker has ruled out. The likeliest few are searched, each for its share of the time, and
/// our turns are pooled by those shares. No tree is carried over here: the guesses of the
/// next tick are other positions.
fn pv_guess_decide(t: &Tracker, pb: &Playbook, net: &'static victris_engine::pvnet::PvNet, s: &State, started: Instant, deadline: u64) -> Option<Decision> {
    use victris_engine::pvsearch::{PvConfig, Search};
    let e = &t.engine;
    let me = t.me;
    let key = (t.seed, me);
    let mine = s.fighters[me];
    // what the opponent was expected to do, from each position it was believed to be in
    let mut sources: Vec<(State, f32, Vec<(RawTurn, u32)>, RawTurn)> = Vec::new();
    let flown = PV_FLOWN.with(|k| k.borrow_mut().remove(&key));
    match PV_GUESSES.with(|g| g.borrow_mut().remove(&key)) {
        Some(g) if g.tick + 1 == s.tick => {
            PV_KEPT.with(|k| k.borrow_mut().remove(&key));
            for p in g.guesses {
                sources.push((p.state, p.weight, p.theirs, g.ours));
            }
        }
        _ => {
            if let Some(k) = PV_KEPT.with(|k| k.borrow_mut().remove(&key)) {
                if k.tick + 1 == s.tick {
                    let mut search = Search::new(e, net, PvConfig { blind: pb.blind_for(me), corner: pb.corner_for(me, &e.map.name), known: pb.tree_pv_known, reach: pb.tree_pv_frost_reach, whole: pb.tree_pv_whole_list, dodge: pb.tree_pv_dodge, dodge_into: pb.tree_pv_dodge_into, even_root: pb.wide_root(), c: pb.pull(), ..PvConfig::default() });
                    pv_model(&mut search, pb, &e.map.name, me);
                    search.start_from(k.tree);
                    let theirs: Vec<(RawTurn, u32)> = search.root()[1 - me].iter().map(|a| (a.0, a.1)).collect();
                    sources.push((k.root, 1.0, theirs, k.ours));
                }
            } else if let Some(k) = flown.filter(|k| k.tick + 1 == s.tick) {
                sources.push((k.root, 1.0, k.theirs, k.ours));
            }
        }
    }
    // where that leaves the opponent now: (its fighter, weight)
    // (with `Tracker::healing` each with the pads as it left them)
    let mut places: Vec<(victris_engine::state::Fighter, f32, [victris_engine::state::Pad; victris_engine::map::MAX_PADS])> = Vec::new();
    let mut happened = Vec::new();
    for (from, weight, theirs, ours) in sources.iter() {
        let total: f32 = theirs.iter().map(|a| a.1 as f32).sum();
        if total <= 0.0 {
            continue;
        }
        for (turn, n) in theirs.iter().filter(|a| a.1 > 0) {
            let mut turns = [RawTurn::IDLE; 2];
            turns[me] = *ours;
            turns[1 - me] = RawTurn { attack: victris_engine::turn::AttackIn::None, ..*turn };
            let mut next = *from;
            e.step_events(&mut next, &turns, &mut happened);
            let mut o = next.fighters[1 - me];
            let mut fits = 1.0;
            let mut pads = s.pads;
            if t.healing {
                // Its hp and the pads are this guess's own: healed where it walked onto a pad, less what the zone took.
                // Of our hits we are told, so those of the guess do not count, and one that differs there is hardly right.
                let hurt = hits_on(&happened, 1 - me);
                o.hp = (o.hp + hurt - t.told_hurt).max(1);
                o.alive = true;
                if hurt != t.told_hurt {
                    fits = 0.01;
                }
                for (i, d) in e.map.pads.iter().enumerate() {
                    if !can_see(&e.rules, &e.map, mine.pos, d.pos) {
                        pads[i] = next.pads[i];
                    } else if s.pads[i].available != next.pads[i].available {
                        // the pad is in view and says otherwise
                        fits *= 0.01;
                        if next.pads[i].available {
                            match d.kind {
                                victris_engine::map::PadKind::Health => o.hp = (o.hp + e.rules.pickups.as_ref().and_then(|p| p.health.as_ref()).map_or(0, |h| h.amount)).min(e.rules.max_hp),
                                victris_engine::map::PadKind::Power => o.power_until = s.fighters[1 - me].power_until,
                            }
                        }
                    }
                }
            }
            let on_map = o.pos[0] >= 0 && o.pos[1] >= 0 && o.pos[0] < e.map.w && o.pos[1] < e.map.h;
            if !o.alive || !on_map || o.pos == mine.pos || can_see(&e.rules, &e.map, mine.pos, o.pos) {
                continue;
            }
            if !t.possible.get((o.pos[1] * e.map.w + o.pos[0]) as usize).copied().unwrap_or(false) {
                continue;
            }
            let w = fits * weight * *n as f32 / total;
            match places.iter_mut().find(|p| p.0 == o && p.2 == pads) {
                Some(p) => p.1 += w,
                None => places.push((o, w, pads)),
            }
        }
    }
    // For measuring only: the arena's true state (`ARENA_ORACLE`) in place of the guesses.
    if let Some(truth) = PV_ORACLE.with(|o| *o.borrow()) {
        places = vec![(truth.fighters[1 - me], 1.0, if t.healing { truth.pads } else { s.pads })];
    }
    if places.is_empty() {
        // nothing the search expected fits what we see: the tracker's own guess
        places.push((s.fighters[1 - me], 1.0, s.pads));
    }
    places.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    places.truncate(pb.tree_pv_fog_guesses.clamp(1, 8) as usize);
    let sum: f32 = places.iter().map(|p| p.1).sum::<f32>().max(1e-9);
    if let Some(truth) = PV_TRUTH.with(|o| *o.borrow()) {
        use std::sync::atomic::Ordering::Relaxed;
        let real = truth.fighters[1 - me].pos;
        let on: f32 = places.iter().filter(|p| p.0.pos == real).map(|p| p.1).sum::<f32>() / sum;
        let ghost = s.fighters[1 - me].pos;
        PV_GUESS_STATS[0].fetch_add(1, Relaxed);
        PV_GUESS_STATS[1].fetch_add((on * 1e6) as u64, Relaxed);
        PV_GUESS_STATS[2].fetch_add((places[0].0.pos == real) as u64, Relaxed);
        PV_GUESS_STATS[3].fetch_add((chebyshev(places[0].0.pos, real) <= 1) as u64, Relaxed);
        PV_GUESS_STATS[4].fetch_add((ghost == real) as u64, Relaxed);
        PV_GUESS_STATS[5].fetch_add((chebyshev(ghost, real) <= 1) as u64, Relaxed);
        PV_GUESS_STATS[6].fetch_add(places.len() as u64, Relaxed);
        PV_GUESS_STATS[7].fetch_add(places.iter().filter(|p| can_see(&e.rules, &e.map, mine.pos, p.0.pos)).count() as u64, Relaxed);
        let open = t.possible.iter().filter(|p| **p).count() as u32;
        let inside = t.possible.get((real[1] * e.map.w + real[0]) as usize).copied().unwrap_or(false);
        PV_GUESS_LAST.with(|l| l.set(Some(GuessSeen { on_truth: on, off_by: chebyshev(places[0].0.pos, real), guesses: places.len() as u32, possible: open, truth_possible: inside })));
    }
    // (what their shots from out of sight cost each of our moves)
    let blind_shots = crate::dark::shots(t, pb, s);
    let dark = crate::dark::risks(t, pb, blind_shots.as_ref());
    let begun = started.elapsed().as_millis() as u64;
    let mut pooled: Vec<(RawTurn, f32, f32)> = Vec::new();
    let mut earned: Vec<(RawTurn, f32)> = Vec::new();
    let mut guesses: Vec<PvGuess> = Vec::new();
    let mut first: Option<(State, [Vec<(RawTurn, u32, f64)>; 2], f64)> = None;
    let (mut done, mut spent) = (0u32, 0.0f32);
    // everything but the tree on the GPU
    let mut flow = if flow_on(pb) && pb.tree_pv_gpu_guess { crate::gpuflow::seat(&pb.tree_pv_gpu_dir, pb.flow_ways(), e, None) } else { None };
    if let Some(f) = flow.as_mut() {
        f.weight = stake(t, s);
        if pb.tree_iters == 0 {
            f.by = Some(started + std::time::Duration::from_millis(deadline));
        }
    }
    // the big network on the GPU, when this map has one and the GPU is well
    let mut seat = if flow.is_some() || pb.tree_pv_known || !pb.tree_pv_model_dir.is_empty() || !pb.tree_pv_gpu_guess { None } else { crate::gpu::seat(&pb.tree_pv_gpu_dir, &e.map.name) };
    let mut note = if flow.is_some() { "pv-gpu-flow-guess" } else if seat.is_some() { "pv-gpu-guess" } else { "pv-guess" };
    crate::chip::think(1, || chip_need(t, s, false, pb, deadline.saturating_sub(begun), &[]));
    // the searches' values of their roots for fighter 0, weighted by their guesses
    let mut value_sum = 0.0f32;
    // with tree_pv_blind_spread every guess's search may aim our blind attacks at any guess's
    // tile, so the same shots are on offer in all of them and their shares pool
    let mut blind_tiles: [victris_engine::pvsearch::Aim; 2] = [[None; 3]; 2];
    if pb.tree_pv_blind_spread {
        for (i, p) in places.iter().take(3).enumerate() {
            blind_tiles[me][i] = Some(p.0.pos);
        }
    }
    // for each search on the GPU: ms since the turn came at its start, its end, and when it ended
    let mut times: Vec<[u64; 3]> = Vec::new();
    // the position with one of the guesses in it, and how it is searched
    let start = |(o, _, pads): &(victris_engine::state::Fighter, f32, _)| {
        let mut root = *s;
        root.pads = *pads;
        // what is known of the opponent wherever it stands (its hp, from the hits we saw land) stays
        let known = root.fighters[1 - me];
        root.fighters[1 - me] = victris_engine::state::Fighter { hp: if t.healing { o.hp } else { known.hp }, ..*o };
        if pb.tree_pv_fog_timers {
            let o = &mut root.fighters[1 - me];
            o.cd_attack.iter_mut().zip(&known.cd_attack).for_each(|(a, k)| *a = (*a).max(*k));
            o.power_until = o.power_until.max(known.power_until);
        }
        let lead_at = if pb.tree_pv_unseen_lead { pb.tree_pv_lead } else { 0 };
        let mut config = PvConfig { tactics: tactics(pb, e), lead_at, lanes: pb.tree_pv_unseen_lanes, odds: pb.tree_pv_unseen_odds as u8, rays: pb.tree_pv_rays as usize, frosts: pb.tree_pv_frosts as usize, blind: pb.blind_for(me), corner: pb.corner_for(me, &e.map.name), blind_tiles, known: pb.tree_pv_known, reach: pb.tree_pv_frost_reach, whole: pb.tree_pv_whole_list, dodge: pb.tree_pv_dodge, dodge_into: pb.tree_pv_dodge_into, even_root: pb.wide_root(), c: pb.pull(), ..root_of(t, pb, &root) };
        if let Some(dark) = &dark {
            config.root_price[me].iter_mut().zip(dark).for_each(|(p, hp)| *p += hp * pb.unseen_price as f32);
        }
        (root, config)
    };
    // several trees take the guesses side by side, each some of them: all are searched here
    let mut at_once = None;
    if let Some(f) = flow.as_mut().filter(|f| f.trees() > 1) {
        let of: Vec<_> = places.iter().map(|p| { let (root, cfg) = start(p); victris_gpusearch::many::Guess { root, cfg, weight: p.1 / sum } }).collect();
        let lines = [pb.tree_iters, pb.tree_pv_flow_lines].into_iter().find(|n| *n > 0).unwrap_or(u32::MAX);
        let end = (pb.tree_iters == 0).then(|| started + std::time::Duration::from_millis(deadline));
        match f.guesses(e, Some(net), &of, lines, end) {
            Ok(all) => at_once = Some(all.into_iter()),
            // (as below)
            Err(why) => {
                flow = None;
                note = if why == crate::gpuflow::Nothing::NotCovered { "pv-guess" } else { "pv-guess-lost" };
            }
        }
    }
    for place in places.iter() {
        // A search on the GPU may end some ms after its time, waiting for the last answers. When that has used up
        // the move's time, the guesses left, which have the smallest weights, are not searched: each would take its
        // first batch, 3 ms and such a wait on top.
        if flow.is_some() && at_once.is_none() && done > 0 && pb.tree_iters == 0 && started.elapsed().as_millis() as u64 + 5 > deadline {
            break;
        }
        let weight = place.1 / sum;
        let (root, config) = start(place);
        spent += weight;
        let until = begun + (deadline.saturating_sub(begun) as f32 * spent) as u64;
        let share = if pb.tree_iters > 0 { ((pb.tree_iters as f32 * weight) as u32).max(1) } else { 0 };
        let mut found = None;
        if let Some(all) = &mut at_once {
            let Some((f, at)) = all.next().flatten() else { continue };
            times.push(at.map(|t| t.saturating_duration_since(started).as_millis() as u64));
            found = Some(f);
        } else if let Some(f) = flow.as_mut() {
            // (a guess with next to none of the time left gets 3 ms, as below)
            let from = started.elapsed().as_millis() as u64;
            let left = until.saturating_sub(from).max(3);
            let end = if share > 0 { None } else { Some(Instant::now() + std::time::Duration::from_millis(left)) };
            times.push([from, from + left, 0]);
            // (`tree_pv_flow_lines` by the guesses' weights)
            let most = if pb.tree_pv_flow_lines > 0 { ((pb.tree_pv_flow_lines as f32 * weight) as u32).max(1) } else { u32::MAX };
            match f.search(e, Some(net), &root, &config, None, if share > 0 { share } else { most }, end, None, None) {
                Ok(f) if f.stamp.is_some() => found = Some(f),
                Err(crate::gpuflow::Nothing::Late) if done > 0 => break,
                other => {
                    // the rest of the guesses, and this one if it found nothing, as without the setting: on
                    // the processor when the GPU went quiet
                    let silent = other.as_ref().err() != Some(&crate::gpuflow::Nothing::NotCovered);
                    (flow, found) = (None, other.ok());
                    note = if silent { "pv-guess-lost" } else { "pv-guess" };
                    if !silent {
                        seat = crate::gpu::seat(&pb.tree_pv_gpu_dir, &e.map.name);
                    }
                }
            }
        }
        let (r, gained, value, lines) = if let Some(f) = found {
            if let Some(t) = times.last_mut().filter(|t| t[2] == 0) {
                t[2] = started.elapsed().as_millis() as u64;
            }
            (f.root, f.earned, f.value, f.lines)
        } else {
            let search_with = |net: &'static victris_engine::pvnet::PvNet| {
                let mut search = Search::new(e, net, config);
                search.root_known = pv_known(t, pb, s);
                pv_model(&mut search, pb, &e.map.name, me);
                search
            };
            let mut search = search_with(seat.as_ref().map_or(net, |b| b.net()));
            let mut lines = 0u32;
            // on the GPU: a guess with a small part of the time has fewer lines under way, about the
            // same part of its lines as a whole move's; one with next to none left gets 3 ms
            let mut on_gpu = false;
            // (batches of the last guess that are not back after a wait are a silence too)
            let mut lost = true;
            if let Some(b) = seat.as_ref().filter(|b| b.rested()) {
                let left = until.saturating_sub(started.elapsed().as_millis() as u64).max(3);
                let most = pb.tree_pv_flight as usize;
                let flight = if share > 0 { share as usize / 100 } else { most * left as usize / deadline.max(1) as usize }.clamp(64.min(most), most);
                let how = victris_engine::pvsearch::Batching { grace: std::time::Duration::ZERO, ..gpu_batching(pb, flight) };
                let end = if share > 0 { None } else { Some(Instant::now() + std::time::Duration::from_millis(left)) };
                let r = search.iterate_batched(&root, if share > 0 { share } else { u32::MAX }, gpu_cores(pb), end, b.gpu(), how);
                lines = r.lines;
                if r.gave_up {
                    b.stalled();
                }
                lost = r.gave_up;
                on_gpu = !r.gave_up && lines > 0;
            }
            if seat.is_some() && !on_gpu {
                // the GPU went quiet: this guess and the rest of them as without it. When it is well
                // and there was only no time left for a batch, this guess alone is
                if lost {
                    seat = None;
                    note = "pv-guess-lost";
                }
                if lines < 1000 {
                    search = search_with(net);
                    lines = 0;
                }
            }
            while !on_gpu && share > 0 {
                let chunk = share.saturating_sub(lines).min(500);
                search.iterate(&root, chunk);
                lines += chunk;
                if lines >= share {
                    break;
                }
            }
            if !on_gpu && share == 0 {
                lines += lines_by(&mut search, &root, started + std::time::Duration::from_millis(until));
            }
            let found = (search.root(), search.root_earned(), search.value(), lines);
            search.end();
            found
        };
        done += lines;
        let visits: f32 = r[me].iter().map(|a| a.1 as f32).sum::<f32>().max(1.0);
        for a in gained[me].iter() {
            let part = weight * a.1 / visits;
            match earned.iter_mut().find(|b| b.0 == a.0) {
                Some(b) => b.1 += part,
                None => earned.push((a.0, part)),
            }
        }
        for a in r[me].iter() {
            let part = weight * a.1 as f32 / visits;
            match pooled.iter_mut().find(|b| b.0 == a.0) {
                Some(b) => {
                    b.2 = (b.2 * b.1 + a.2 * part) / (b.1 + part).max(1e-9);
                    b.1 += part;
                }
                None => pooled.push((a.0, part, a.2)),
            }
        }
        value_sum += weight * value;
        if first.is_none() {
            let wide = |x: usize| r[x].iter().map(|a| (a.0, a.1, a.2 as f64)).collect::<Vec<_>>();
            first = Some((root, [wide(0), wide(1)], value as f64));
        }
        guesses.push(PvGuess { state: root, weight, theirs: r[1 - me].iter().map(|a| (a.0, a.1)).collect() });
    }
    let took = started.elapsed().as_millis() as u64;
    if !times.is_empty() && pb.tree_iters == 0 && took > deadline + 15 {
        use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
        static SAID: AtomicU32 = AtomicU32::new(0);
        if SAID.fetch_add(1, Relaxed) < 100 {
            eprintln!("gpu search: tick {} over {} guesses took {took} ms of {deadline}; the guesses from {begun} on, each search's start, time and end: {times:?}", s.tick, places.len());
        }
    }
    let (mut turn, _, mut q) = pooled.iter().max_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal)).copied()?;
    if pb.tree_pv_blind_shots {
        // With blind attacks a move's lines are spread over its variants (no attack, a shot at
        // each guess's tile, a burst), so the single most visited turn can be a move few lines
        // chose. So the move comes first, by the lines on all its variants, then its most
        // visited variant (a shot at one guess's tile counts only the lines of that guess).
        let same_move = |a: &RawTurn, b: &RawTurn| a.mv == b.mv && a.dash == b.dash;
        let best_move = pooled
            .iter()
            .map(|a| (a.0, pooled.iter().filter(|b| same_move(&a.0, &b.0)).map(|b| b.1).sum::<f32>()))
            .max_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))
            .map(|a| a.0)?;
        let pick = pooled
            .iter()
            .filter(|b| same_move(&best_move, &b.0))
            .max_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))?;
        (turn, q) = (pick.0, pick.2);
    }
    if let Some(i) = pv_wander(t, pb, s.tick, &pooled.iter().map(|a| a.1).collect::<Vec<_>>()) {
        (turn, q) = (pooled[i].0, pooled[i].2);
    }
    if let Some(i) = dark.as_ref().filter(|_| pb.unseen_near > 0.0).and_then(|d| crate::dark::safer(&pooled, d, &crate::dark::in_the_air(t, s), pb.unseen_near as f32, pb.unseen_worth as f32)) {
        (turn, q) = (pooled[i].0, pooled[i].2);
    }
    if let Some(i) = crate::dark::closed(t, pb, s, &pooled, &turn) {
        (turn, q) = (pooled[i].0, pooled[i].2);
    }
    if let Some(shot) = blind_shots.as_ref().and_then(|b| b.fired(turn, mine.pos, pb.unseen_fire as f32)) {
        turn = shot;
    }
    if let Some(i) = pv_roam(t, pb, s, guesses.first().map(|g| g.state.fighters[1 - me].pos).unwrap_or(mine.pos), false, &pooled) {
        (turn, q) = (pooled[i].0, pooled[i].2);
    }
    if let Some((root, mut acts, _)) = first {
        // what is shown of this decision: the first guess's position, with our turns as pooled
        // over every guess (their shares of the lines, their mean results) and the pooled value
        acts[me] = pooled.iter().map(|a| (a.0, (a.1 * done as f32).round() as u32, a.2 as f64)).collect();
        let mut kept: [Vec<(RawTurn, f32)>; 2] = Default::default();
        kept[me] = earned.iter().map(|a| (a.0, a.1 * done as f32)).collect();
        LAST_ROOT.with(|l| *l.borrow_mut() = Some(RootSeen { root, acts, value: value_sum as f64, sims: done, reused: 0, weighed: Vec::new(), mixed: None, earned: kept }));
    }
    PV_GUESSES.with(|g| {
        let mut g = g.borrow_mut();
        g.retain(|other, _| other.0 == key.0);
        g.insert(key, PvGuesses { tick: s.tick, ours: turn, guesses });
    });
    Some(Decision { turn, sims: done, score: q as f64, note })
}

/// Whether `pv_ponder` has a tree to grow now: the most cores it can use, or none.
pub fn pv_to_ponder(t: &Tracker) -> Option<usize> {
    let now = t.belief.as_ref()?.tick;
    let key = (t.seed, t.me);
    let kept = PV_KEPT.with(|k| k.borrow().get(&key).is_some_and(|k| k.tick == now)) || PV_FLOWN.with(|k| k.borrow().get(&key).is_some_and(|k| k.tick == now));
    kept.then_some(1)
}

/// Pondering for the learned search: after `decide` has sent its turn, more lines under that
/// turn in the tree it kept, so next tick's search starts further along. Runs until `lines`
/// lines are done or `until` has passed, whichever comes first (give `u32::MAX` lines to go by
/// time alone), and returns the lines done; 0 when the last decision was not the learned
/// search's with the opponent in sight. Call it from the thread that called `decide`, in the
/// wait for the next tick; that wait is not charged to the match budget.
pub fn pv_ponder(t: &Tracker, pb: &Playbook, lines: u32, until: Option<Instant>) -> u32 {
    if pb.tree_pv_dir.is_empty() {
        return 0;
    }
    let e = &t.engine;
    let Some(net) = pv_net(&format!("{}/{}.json", pb.tree_pv_dir, e.map.name)) else { return 0 };
    let key = (t.seed, t.me);
    // the live loop asks for a slice of a few lines at a time and looks for the next frame in
    // between; a batch takes longer than such a slice, so on the GPU it is 5 ms of batches instead
    let live = lines <= 512 && until.is_none();
    let (count, end) = if live { (u32::MAX, Some(Instant::now() + std::time::Duration::from_millis(5))) } else { (lines, until) };
    if let Some(mut k) = PV_FLOWN.with(|k| k.borrow_mut().remove(&key)) {
        let seat = crate::gpuflow::seat(&pb.tree_pv_gpu_dir, pb.flow_ways(), e, Some(k.stamp));
        let more = seat.and_then(|mut s| s.ponder(t.me, &k.ours, count, end));
        let done = more.as_ref().map_or(0, |m| m.0);
        if let Some((_, theirs)) = more {
            k.theirs = theirs;
        }
        PV_FLOWN.with(|m| m.borrow_mut().insert(key, k));
        return done;
    }
    // only the tree of the turn just sent is ever used again: after a turn without a search
    // (stunned, say) the one kept is a tick old already
    if pv_to_ponder(t).is_none() {
        return 0;
    }
    let Some(k) = PV_KEPT.with(|k| k.borrow_mut().remove(&key)) else { return 0 };
    // a tree of the big network grows on the GPU or not at all
    let seat = if k.big { crate::gpu::seat(&pb.tree_pv_gpu_dir, &e.map.name) } else { None };
    if k.big && seat.is_none() {
        PV_KEPT.with(|m| m.borrow_mut().insert(key, k));
        return 0;
    }
    let (net, nodes) = match &seat {
        Some(b) => (b.net(), pb.tree_pv_gpu_nodes),
        None => (net, pb.tree_pv_nodes),
    };
    let mut search = victris_engine::pvsearch::Search::new(e, net, victris_engine::pvsearch::PvConfig { max_nodes: nodes as usize, blind: pb.blind_for(t.me), corner: pb.corner_for(t.me, &e.map.name), known: pb.tree_pv_known, reach: pb.tree_pv_frost_reach, whole: pb.tree_pv_whole_list, dodge: pb.tree_pv_dodge, dodge_into: pb.tree_pv_dodge_into, even_root: pb.wide_root(), c: pb.pull(), ..Default::default() });
    pv_model(&mut search, pb, &e.map.name, t.me);
    search.start_from(k.tree);
    let mut done = 0u32;
    if let Some(b) = &seat {
        if let Some(r) = search.ponder_batched(&k.root, t.me, &k.ours, count, gpu_cores(pb), end, b.gpu(), gpu_batching(pb, pb.tree_pv_flight as usize)) {
            done = r.lines;
            if r.gave_up {
                b.stalled();
            }
        }
    } else if pb.tree_pv_threads > 1 {
        done = search.ponder_threads(&k.root, t.me, &k.ours, lines, pb.tree_pv_threads as usize, until).unwrap_or(0);
    } else {
        while done < lines && until.map(|u| Instant::now() < u).unwrap_or(true) {
            let chunk = (lines - done).min(200);
            if !search.ponder(&k.root, t.me, &k.ours, chunk) {
                break;
            }
            done += chunk;
        }
    }
    let tree = search.into_tree();
    PV_KEPT.with(|m| m.borrow_mut().insert(key, PvKept { tick: k.tick, root: k.root, ours: k.ours, big: k.big, tree }));
    done
}

/// Drops what the learned search keeps between ticks on this thread: its tree and its guesses
/// at a hidden opponent, for every match. Call it when a match ends, on the thread that called
/// `decide` (the kept things live there); a finished match's last tree is otherwise held until
/// the next match's first decision by the learned search.
pub fn pv_forget() {
    PV_KEPT.with(|k| k.borrow_mut().clear());
    PV_FLOWN.with(|k| k.borrow_mut().clear());
    PV_GUESSES.with(|g| g.borrow_mut().clear());
    PV_SEEN.with(|m| m.borrow_mut().clear());
    PV_ROAM.with(|m| m.borrow_mut().clear());
}

/// How many matches' trees and guesses the learned search holds on this thread (for tests).
pub fn pv_kept() -> (usize, usize) {
    (PV_KEPT.with(|k| k.borrow().len()) + PV_FLOWN.with(|k| k.borrow().len()), PV_GUESSES.with(|g| g.borrow().len()))
}

/// ARENA_ROOTS=file: for every tree decision, the position's hash and what the search made of it
/// (its root value, for fighter 0), so the raw-board judgment can train on the search's own
/// verdicts (`rawfit` reads roots.txt next to the replays).
fn dump_root(e: &victris_engine::Engine, s: &State, value0: f64) {
    let Some(path) = std::env::var_os("ARENA_ROOTS") else { return };
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "{} {:.3}", e.state_hash(s), value0);
    }
}


#[cfg(test)]
mod dice_tests {
    use super::*;

    /// The two fighters' draws, and one fighter's draws on successive ticks, must have nothing
    /// to do with each other, for the draw seeds the lesson and scoring games use (1 and 2) and
    /// both ways round of the seats.
    #[test]
    fn two_fighters_dice_are_not_tied_together() {
        let book = |seed: u64| Playbook { tree_pv_wander_seed: seed, ..Playbook::default() };
        let corr = |a: &[f64], b: &[f64]| {
            let n = a.len() as f64;
            let (ma, mb) = (a.iter().sum::<f64>() / n, b.iter().sum::<f64>() / n);
            let cov: f64 = a.iter().zip(b).map(|(x, y)| (x - ma) * (y - mb)).sum::<f64>() / n;
            let sd = |v: &[f64], m: f64| (v.iter().map(|x| (x - m) * (x - m)).sum::<f64>() / n).sqrt();
            cov / (sd(a, ma) * sd(b, mb))
        };
        let draws = |seed: u64, me: usize, salt: u64, shift: i32| -> Vec<f64> {
            let pb = book(seed);
            (900_000..900_400i64).flat_map(|game| (0..12).map(move |tick| (game, tick))).map(|(game, tick)| PvDice::new(game, tick + shift, &pb, me, salt).next()).collect()
        };
        for salt in [0x6a09_e667_f3bc_c909u64, 0x2545_f491_4f6c_dd1d] {
            // seats as given (book 1 is fighter 0, book 2 fighter 1) and swapped
            for (first, second) in [(1u64, 2u64), (2, 1)] {
                let (a, b) = (draws(first, 0, salt, 0), draws(second, 1, salt, 0));
                let c = corr(&a, &b);
                assert!(c.abs() < 0.06, "the two fighters' draws correlate {c:.3} (draw seeds {first} and {second})");
                let mean = a.iter().sum::<f64>() / a.len() as f64;
                assert!((mean - 0.5).abs() < 0.02, "the draws average {mean:.3}");
            }
            // one fighter, this tick and the next
            let c = corr(&draws(1, 0, salt, 0), &draws(1, 0, salt, 1));
            assert!(c.abs() < 0.06, "a fighter's draws on successive ticks correlate {c:.3}");
        }
        // the same fighter under the two uses (drawn turns and walks)
        let c = corr(&draws(1, 0, 0x6a09_e667_f3bc_c909, 0), &draws(1, 0, 0x2545_f491_4f6c_dd1d, 0));
        assert!(c.abs() < 0.06, "the draws of the two uses correlate {c:.3}");
    }
}

#[cfg(test)]
mod batch_tests {
    use super::*;

    /// Batches are a quarter of the lines under way, two of them out, and lines count turn by
    /// turn, until the playbook says otherwise; a guess's smaller flight has smaller batches.
    #[test]
    fn batches_as_the_playbook_says() {
        let how = |v: Value, flight: usize| {
            let h = gpu_batching(&Playbook::from_json("test", &v), flight);
            (h.least, h.deep, h.by_pair, h.again, h.cap)
        };
        assert_eq!(how(serde_json::json!({"tree_pv_flight": 1024}), 1024), (256, 2, false, false, 0.0));
        assert_eq!(how(serde_json::json!({"tree_pv_flight": 1024}), 100), (25, 2, false, false, 0.0));
        let v = serde_json::json!({"tree_pv_flight": 256, "tree_pv_flight_batch": 64, "tree_pv_flight_out": 3, "tree_pv_flight_pairs": true});
        assert_eq!(how(v.clone(), 256), (64, 3, true, true, 1.0));
        assert_eq!(how(v, 128), (32, 3, true, true, 1.0));
    }
}
