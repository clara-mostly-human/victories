# MacBook Air's 5-tick costly runs: exact commands (Dec 22, 12:10 AM New York)

**Build:** `c4fbdf637`, plain CPU build (`cargo build --release -p marshal --bin grow3`), store VERSION 11, `--slabs 0`. Run under `nice -n 19`.

**1. costly/columns** (running since Dec 21, 11:52 PM New York; 36 positions from an earlier start at 11:45 PM are in the same store). Run in the columns folder (`columns.txt` + `games/`):
`grow3 --list columns.txt --ticks costly/columns.txt --ticks-order 1 --maxdist 6 --max 5 --bound 1 --slabs 0 --vs songbirdx_com --entries 6000000 --threads 6 --budget 60 --one-bits 24 --near-bits 24 --store columns5.store --store-min 4 --store-merge 3000000 --pairs 0 --out costly-columns5.jsonl`

**2. costly/arena, from the FRONT** (line 1 of `costly/arena.txt` onward; 5,737 lines, first line `g5704747_4bc77aca 268 60`). A cloud machine runs the same list from the END backwards into its own store. Run in the open-map folder (`arena-oldest-first.txt` + `games/`):
`grow3 --list arena-oldest-first.txt --ticks costly/arena.txt --ticks-order 1 --maxdist 6 --max 5 --bound 1 --slabs 0 --vs songbirdx_com --entries 6000000 --threads 6 --budget 60 --one-bits 24 --near-bits 24 --store arena5.store --store-min 4 --store-merge 3000000 --pairs 0 --out costly-arena5.jsonl`
- `--list` only says where to find the games: any list that holds all 434 open-map games does the same, and does not change the store. The order comes from `--ticks` with `--ticks-order 1`.
- Meeting point: the cloud machine posts how far it has got (the line of `costly/arena.txt` it has reached). The Air stops when its next line is one the cloud has done. A position solved by both costs time and nothing else: the merge keeps one record.

**3. Then every close position of columns:** the "5-tick fill of columns" command below (`--budget 20 --entries 3000000 --all-ticks 1`), on the same `columns5.store`.

**Merging the Air's and the cloud's stores:** the same build and the same flags (`--slabs 0`, `--max 5`, `--bound 1`, `--one-bits 24`, `--near-bits 24`) on both sides. Stop each solver at the end of a run so `X.store.log` is empty, then copy one store's files next to the other's under the next free numbers (`X.store.rN`, `.rN+1`, ...). "other worth" above 0 after that is a fault.

---

