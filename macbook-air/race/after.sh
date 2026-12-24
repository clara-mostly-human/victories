#!/bin/zsh
# after.sh BUILDLOG CMD...: waits for a build, puts it in place, runs CMD
until grep -q EXIT $1; do sleep 1; done
/Users/me/Projects/victris/race/put.sh $1 || exit 1; shift; cd /Users/me/Projects/victris/race; "$@"
