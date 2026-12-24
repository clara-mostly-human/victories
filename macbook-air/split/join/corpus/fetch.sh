# brings the chosen replays from the corpus branch (the user's own repository), in one batch, and unpacks them into lad2/
cd /Users/me/Projects/victris/split/join/corpus
git checkout -q FETCH_HEAD --pathspec-from-file=paths.txt
mkdir -p lad2
while read p; do b=${p##*/}; gzip -dc $p > lad2/${b%.gz}; done < paths.txt
ls lad2 | wc -l; du -sh lad2; date
