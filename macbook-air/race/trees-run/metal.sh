T=$HOME/Projects/victris/race; cd $T/trees-build/field-marshal || exit 1
cargo test --release -p victris-gpusearch --test metal -- --nocapture
GPUSEARCH_NETS=$T/trees-build/data/scout-nets/isolation-c220-p200-a70 cargo test --release -p victris-gpusearch --test metal -- --nocapture
