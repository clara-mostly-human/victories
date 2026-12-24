# while foot-soldier is off the ladder: speed of v37, of v36, and two games against each other for late turns. From race/next, because the playbooks' paths start there.
cd ~/Projects/victris/race/next; F=field-marshal/target/release/fleet; export TMPDIR=$PWD/tmp; mkdir -p $TMPDIR
echo "$(date +%T) speed new"; $F speed rel/new 2>&1
echo "$(date +%T) speed old"; $F speed rel/old 2>&1
echo "$(date +%T) speed new again"; $F speed rel/new 2>&1
echo "$(date +%T) duel"; $F duel rel/new rel/old --games ${GAMES:-3} --seed 11 2>&1
echo "$(date +%T) WINDOW DONE"
