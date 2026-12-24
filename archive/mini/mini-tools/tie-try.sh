while pgrep -f "waves-kit13b-run.sh" >/dev/null; do sleep 2; done
cd /Volumes/Projects/victris-waves/field-marshal && python3 -I - <<'P'
p='crates/gpusearch/tests/ocean.rs'; s=open(p).read()
a='''                assert!(off < 1e-5, "{map}, start {seed}: values off by up to {off:.1e}");
                Some(a.iter().filter(|(key, v)| b.get(key).is_none_or(|o| o.0 != v.0)).count() + b.len().abs_diff(a.len()))
'''
b='''                let other = a.iter().filter(|(key, v)| b.get(key).is_none_or(|o| o.0 != v.0)).count() + b.len().abs_diff(a.len());
                println!("{map}, start {seed}, step {k}: {other} positions other, values off by up to {off:.1e}");
                assert!(other > 0 || off < 1e-5, "{map}, start {seed}: the same lines, values off by up to {off:.1e}");
                Some(other)
'''
assert s.count(a)==1; open(p,'w').write(s.replace(a,b))
P
git diff --stat | cat
for n in isolation-c100-p90 isolation-c140-p90; do echo "== $n"; GPUSEARCH_NETS=/Volumes/Projects/victris/data/scout-nets/$n CARGO_BUILD_JOBS=4 taskpolicy -b nice -n 20 cargo test --release -p victris-gpusearch --test ocean -- --nocapture it_is_the 2>&1 | tee /private/tmp/claude-501/s/780094771699/scratchpad/tie-$n.txt | grep -E "start|parted|panicked|test result" | grep -v ": 0 positions other" | cut -c1-220; done
git diff > /private/tmp/claude-501/s/780094771699/scratchpad/tie-try.patch; git checkout -q -- crates/gpusearch/tests/ocean.rs; git status --short | head -3; date -u +%T
