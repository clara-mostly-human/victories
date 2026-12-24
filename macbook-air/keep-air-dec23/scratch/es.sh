while pgrep -f "release/onepass" > /dev/null; do sleep 1; done
for e in 1.0 0.3 0.6; do zsh /private/tmp/claude-502/s/621602841417/scratchpad/three.sh e$e seesfor:$e --judge; done
