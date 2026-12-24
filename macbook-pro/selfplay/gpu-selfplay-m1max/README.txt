batchplay: our learned search played by many games at once, every position read on the GPU.
Built on the M5 Air for Apple silicon. Needs macOS 26 (the GPU code uses Metal 4). If the program
is refused or fails, build it here:
  cd src/play && cargo build --release && cp target/release/batchplay ../..

1. Does it run (about 10 s)? It must end with one line of results.
  ./batchplay match columns-21 nets/x2.json nets/tonight.json 4 4 100

2. Which setting is fastest (13 s each)? The last number printed is lines a second. "try" can be deleted after.
  for s in "8 512" "8 768" "10 768"; do ./batchplay lessons columns-21 nets/x2.json try ${=s} 3200 9000000 0.0036; done      (zsh)

3. The night's work: columns self-play for lessons, 3,200 lines a position, the 7.87-million network as teacher.
  nohup caffeinate -is ./batchplay lessons columns-21 nets/x2.json lessons 8 768 3200 1000000 7 > lessons.log 2>&1 &
   8 threads, 768 games at once, at most about 11 GB of memory; 1000000 is the first game's number
   (the Air uses 0 and up, so no game is played twice); 7 is hours.
   lessons.log gets a line a minute. The first games end after 5 to 10 minutes.
   Each game is written as it ends, 500 to a file: lessons/g2000.az, g2001.az, ...
   To stop it early: touch lessons/stop (it ends within a second and loses only the games being played).
   In the morning: send back lessons/*.az (about 13 KB a game).

4. A match, 500 games at 400 lines each, one line at a time in every game:
  ./batchplay match columns-21 nets/x2.json nets/tonight.json 250 8 400
   FIRST=250 before the command plays the next 250 starts, not the same ones again.
