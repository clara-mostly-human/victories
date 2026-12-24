# gathers everything that exists only on the mini into one folder on a branch from main
set -u
V=/Volumes/Projects/victris; W=/Volumes/Projects/victris-link; A=$W/archive/mini
cd $W && git switch -q -c archive/mini-2026-12-24 origin/main || exit 1
mkdir -p $A/worktrees $A/commits $A/scripts
for w in /Volumes/Projects/victris /private/tmp/claude-501/s/780094771699/scratchpad/range160/work/range-work/src /Volumes/Projects/victris-{ane,dx,grow3,imit,layers,lists,nightly,odds,pvlog,qm,sb,scouts,snipe,v10fix,waves,waves-old,yard}; do
  n=$(basename $w); [ $n = src ] && n=range160; d=$A/worktrees/$n; mkdir -p $d
  git -C $w log -1 --format='%H %ad %s' --date=short > $d/BASE.txt
  git -C $w diff --binary HEAD > $d/changes.patch; [ -s $d/changes.patch ] || rm $d/changes.patch
  git -C $w ls-files -o --exclude-standard | while read -r f; do mkdir -p "$d/new/$(dirname "$f")"; cp "$w/$f" "$d/new/$f"; done
done
# the solver worktree and branch, as the difference to the pushed branch claude/spy-solver-4, without the two files with real positions
X=':(exclude)*pad40.jsonl'; Y=':(exclude)*tick32.json'
for w in solver solver3; do d=$A/worktrees/$w; mkdir -p $d; echo "origin/claude/spy-solver-4 $(git rev-parse origin/claude/spy-solver-4)" > $d/BASE.txt; git -C /Volumes/Projects/victris-$w diff --binary origin/claude/spy-solver-4 -- . "$X" "$Y" > $d/changes.patch; done
# commits that were never pushed
git -C $V format-patch -1 --stdout claude/few-timing > $A/commits/claude-few-timing.patch
git -C $V format-patch -1 --stdout gpu-twotick > $A/commits/gpu-twotick.patch
git -C $V format-patch -1 --stdout scouts-fault31 > $A/commits/scouts-fault31.patch
git -C $V format-patch --stdout $(git -C $V merge-base d74632615 origin/main)..d74632615 -2 > $A/commits/nightly.patch
git -C $V stash show -p 'stash@{0}' > $A/commits/stash-forced-style.patch
# scripts from the ignored data folder, each content once, and nothing that git already has
cd $V; find data/az data/research data/launchd-agents data/playground -type f \( -name '*.sh' -o -name '*.py' -o -name '*.mjs' -o -name '*.rs' -o -name '*.md' -o -name '*.plist' \) -size -200k ! -path '*/target/*' ! -path '*/node_modules/*' ! -path '*/src/*' | sort > /tmp/keep.$$
: > /tmp/seen.$$
while read -r f; do h=$(git hash-object "$f"); grep -q $h /tmp/seen.$$ && continue; echo $h >> /tmp/seen.$$; git cat-file -e $h 2>/dev/null && [ -n "$(git log --remotes=origin --oneline -1 --find-object=$h 2>/dev/null)" ] && continue; mkdir -p "$A/scripts/$(dirname "$f")"; cp "$f" "$A/scripts/$f"; done < /tmp/keep.$$
rm -f /tmp/keep.$$ /tmp/seen.$$
du -sh $A $A/*; find $A -type f | wc -l; find $A -size +300k -exec ls -la {} \; | cut -c20-
echo KEEP DONE
