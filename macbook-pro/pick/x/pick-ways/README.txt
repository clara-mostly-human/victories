Which way of choosing lines in a batch gives the most lines a move, on one core and the GPU, as the live bot searches.

  ./run.sh            all three maps, about 1 minute of searching each after the build
  ./run.sh arena-21   one map

Needs a Mac with macOS 26, Rust and the command line tools. It wants an idle GPU and one idle fast core: the numbers mean little
beside other work. 512x256 network, 1,024 lines under way, 450 ms a move, trees kept from move to move. Every way searches every
position of the same games, one after the other, so they compare position by position.

  off      today's batches
  v9       the three changes: average of the pair, start again from the root, entry limit 1 (with a better rule than v9's for
           when a stopped line may go again)
  last     the same, but a line that had to wait chooses again at its last position, not from the root
  wave     waves with limit 0.25 and the average of the pair: 1,024 lines go down with no result in between, all are read, all are
           counted. A line that comes to a full position, or to one another line is having read, is dropped
  waves2   the same with two waves of 512, one going down while the other is being read
  waves4   the same with four of 256

It prints, for each: lines a move, and against the first, how much of the time a batch is out, lines a batch, how long the core
waits, stops a line. Send back out/.
