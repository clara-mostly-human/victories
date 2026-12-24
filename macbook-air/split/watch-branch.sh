#!/bin/zsh
# watch-branch.sh: ends when one of the two branches has a commit that out/seen-* doesn't name, or after 9 minutes
cd /Users/me/Projects/victris/split/gpu-new/repo; O=/Users/me/Projects/victris/split/out; U=https://github.com/clara-mostly-human/victories.git
for i in {1..12}; do
  for b in claude/project-thread-xg7ap1 claude/m1max-whole-search; do
    c=$(git ls-remote $U refs/heads/$b | cut -c1-40); f=$O/seen-${b:t}; was=$(cat $f 2>/dev/null)
    if [[ -n $c && $c != $was ]]; then git fetch -q $U $b; echo "$b $(date +%T)"; git log --stat --format='%h %ad %s' --date=format:%H:%M ${was:-2ca554f9}..$c | head -40; echo $c > $f; new=1; fi
  done
  [[ -n $new ]] && exit 0
  sleep 45
done
echo "nothing new $(date +%T)"
