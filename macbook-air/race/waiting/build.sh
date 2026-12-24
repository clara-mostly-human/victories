cd ~/Projects/victris/race/waiting
for v in waiting main; do (cd slow-$v/field-marshal && cargo build --release -p victris-gpusearch --example slow --example compare --example core) > build-$v.log 2>&1; echo "$(date +%T) build $v exit $?"; done
