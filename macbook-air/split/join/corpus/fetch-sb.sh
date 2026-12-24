cd /Users/me/Projects/victris/split/join/corpus
awk '{print $3}' $1/tree-sb.txt > $1/oids-sb.txt
git -c fetch.negotiationAlgorithm=noop fetch origin --no-tags --no-write-fetch-head --recurse-submodules=no --filter=blob:none --stdin < $1/oids-sb.txt || exit 1
date
mkdir -p sb
while read a b oid p; do n=${p##*/}; git cat-file blob $oid | gzip -dc > sb/${n%.gz}; done < $1/tree-sb.txt
ls sb | wc -l; du -sh sb; date
