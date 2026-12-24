The GPU lessons and match program, 5:21 AM Dec 22. As batchplay-3, with two changes to `lessons`:
- the shares saved are the earned visits, not the plain ones
- QUICK=N: a quarter of the positions (DEEP=0.25) are searched with LINES lines and teach the moves, the rest with N lines, to play on
  and for the score alone

  QUICK=800 ./batchplay lessons arena-21 nets/NET.json OUTDIR THREADS GAMES_AT_ONCE 12800 FIRST_ID HOURS

A tree of 12,800 lines may hold 32,000 positions, about 40 MB a game: 128 games at once need about 5 GB. MEM=GB (6 unless given) is the
most the run may use; above it fewer games are played at once. touch OUTDIR/drain: no new games, ends when the last one has ended.
500 games a file, in the order they end, so the first file leans towards short games.
