#!/bin/zsh
# take.sh DIR NAME...: copies the newest files fetched from the shared folder (as many as NAMEs, in the order fetched) to DIR under those names
R=/Users/me/.claude/projects/-Users-mike-Projects-victris/22f62700-fbcd-4f3d-86d2-4b455a47b44c/tool-results; d=$1; shift; mkdir -p $d
b=(${(f)"$(ls -tr $R/mcp-hearthbot-blob-*.bin | tail -$#)"}); for i in {1..$#}; do cp $b[$i] $d/${@[$i]}; echo "$d/${@[$i]} $(stat -f %z $b[$i])"; done
