#!/bin/zsh
# base3.sh TAG: every 10th tick (110 positions), the GPU's solver fed by 1 and 2 slow cores and
# by one core of any kind, then the CPU's solver with 10 threads on the same positions
cd /Users/me/Projects/victris/race
export STEP=10
./mill.sh ${1}w 1 --mills 1 --mill-qos 0
./mill.sh ${1}1 3 --mills 1 --mill-qos 9 --mill-solves 32
./mill.sh ${1}2 3 --mills 2 --mill-qos 9 --mill-solves 16
./mill.sh ${1}f 3 --mills 1 --mill-qos 0 --mill-solves 32
