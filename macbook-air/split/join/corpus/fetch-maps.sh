cd /Users/me/Projects/victris/split/join/corpus
for m in pillars-21 arena-21; do
  git ls-tree -r FETCH_HEAD -- ${(f)"$(cat paths-$m.txt)"} > $1/tree-$m.txt
  awk '{print $3}' $1/tree-$m.txt | git -c fetch.negotiationAlgorithm=noop fetch origin --no-tags --no-write-fetch-head --recurse-submodules=no --filter=blob:none --stdin || exit 1
  mkdir -p sb-$m
  while read a b oid p; do n=${p##*/}; git cat-file blob $oid | gzip -dc > sb-$m/${n%.gz}; done < $1/tree-$m.txt
  ls sb-$m | wc -l; du -sh sb-$m; date
done
