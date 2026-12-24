#!/bin/sh
# the coordinator dropped the plain 8aba84ab9: stop only that build of mine when two-releases.sh starts it
while pgrep -f "^sh .*two-releases.sh$" >/dev/null; do
  P=$(pgrep -f "release build --ref 8aba84ab9"); [ -n "$P" ] && { echo "$P" | xargs kill; date -u +"%T stopped the build of 8aba84ab9"; }
  sleep 2; done; date -u +"%T over"
