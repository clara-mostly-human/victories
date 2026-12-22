# The scout with the isolation network on columns

spy-master's version 11 (`eb086ebae`, live since Dec 22) with these additions, each off unless the playbook turns it on. The crate of the GPU
search is version 11's, byte for byte, so nothing new runs on the chip but shots ahead of a moving target in the searches over guesses, which
the search at an opponent in sight has had since version 10.

| playbook key | what it does |
|---|---|
| `maps` | settings of one map, laid over the others when a match is played there |
| `track_unseen` | hp, timers and pads of an opponent out of sight are worked out from what is shown (da53bdfc0), and how long it has stood in the zone |
| `tree_pv_carry` | the guesses at a hidden opponent go on while we can't act (our own dashes); without it each dash makes the bot forget them |
| `tree_pv_unseen_lead` | shots ahead of a moving target in the searches over guesses too |

`isolation.json`: columns with the network that taught itself in isolation (each side sees only its own view, 512x256 from blank). There the
search decides every tick: before the first sight (`tree_pv_open`) and however long the opponent stays hidden (`tree_pv_fog_ticks` 1000), as in
its lessons. The other two maps as spy-master, with its networks, plus `track_unseen` and `tree_pv_carry`.

**Beside spy-master on one GPU:** a search gets GPU time by the lines it has waiting. This one has `tree_pv_flow_out` 1 and
`tree_pv_flow_waiting` 512 to spy-master's 2 and 2,048. Its store is 800,000 positions, about 0.9 GB.
