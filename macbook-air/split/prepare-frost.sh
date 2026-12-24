#!/bin/zsh
# builds the metal test of 766477e88 (as cargo test does) and speed of both versions, each in a folder of its own
S=/private/tmp/claude-502/s/540789133633/scratchpad; R=/Users/me/Projects/victris/split; export PATH=$HOME/.cargo/bin:$PATH
cd $S/at-7664/field-marshal; nice -n 10 cargo test --release --offline -j 3 -p victris-gpusearch --test metal --no-run --target-dir $S/at-7664/target
python3 -I - <<'P'
for d in ('at-7664', 'at-f771'):
    p = f'/private/tmp/claude-502/s/540789133633/scratchpad/{d}/field-marshal/crates/gpusearch/examples/speed.rs'
    s = open(p).read()
    a = "        while !f.chip.back() {\n"; assert s.count(a) == 1
    if 'f.run(0, None, 1, None)' not in s:
        s = s.replace(a, "        // (added on the Air: what the last wait left out is taken in first)\n        f.run(0, None, 1, None).unwrap();\n" + a)
    if 'set_qos_class_self' not in s:
        a = "fn main() {\n"; assert s.count(a) == 1
        s = s.replace(a, a + "    // (added on the Air: the bots' priority)\n    extern \"C\" {\n        fn pthread_set_qos_class_self_np(class: u32, relative: i32) -> i32;\n    }\n    unsafe { pthread_set_qos_class_self_np(0x21, 0) };\n")
    open(p, 'w').write(s)
P
for d in at-7664 at-f771; do cd $S/$d/field-marshal; nice -n 10 cargo build --release --offline -j 3 -p victris-gpusearch --example speed --target-dir $S/$d/target && cp $S/$d/target/release/examples/speed $R/bin-speed-$d; done
echo built
