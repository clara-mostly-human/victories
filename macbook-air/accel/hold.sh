#!/bin/zsh
# hold.sh on: freezes the accel thread's own jobs on this Mac; hold.sh off: lets them go on.
# They go on by themselves after 4 minutes, in case "off" never comes.
P='accel/(bin|target)|^(nice .*)?bin/(match7|pickloss|livearena[0-9]*|clock) |src/mlx_big.py'
pids() { pgrep -f "$P" | grep -v "^$$\$"; }
case $1 in
  on) for p in $(pids); do kill -STOP $p; done; (sleep 240; $0 off) >/dev/null 2>&1 &! ; ps -o pid,stat,command -p $(pids | paste -sd, -) | cut -c1-90;;
  off) for p in $(pids); do kill -CONT $p; done; echo going;;
esac
