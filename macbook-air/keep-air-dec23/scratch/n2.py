def edit(p,subs):
    s=open(p).read()
    for a,b,*n in subs:
        n=n[0] if n else 1
        assert s.count(a)==n,(p,s.count(a),a[:90]); s=s.replace(a,b)
    open(p,'w').write(s)
edit('gpu/src/last.rs',[("const KERNELS: [&str; 90]","const KERNELS: [&str; 91]")])
edit('gpu/src/wave.rs',[("        q.hope = [1000.0, -1000.0];\n","        q.hope = [1000.0, -1000.0];\n        q.firm = [0; 4];\n        q.now = 0;\n")])
edit('gpu/src/wave2.metal',[
("        const float goal = min(mix[z].holds, z == 0 ? q.b : -q.a);\n        if (lane == 0) aims[place * 2 + z].least = goal - 0.25f * h.eps;\n        if (r <= 2) continue;\n",
"""        const float goal = min(mix[z].holds, z == 0 ? q.b : -q.a);
        // (a mix that is new and does not do for what is asked: there are better turns to come, nothing is done for this one)
        const bool idle = firm[z] == 0 && mix[z].holds < (z == 0 ? q.b : -q.a) - eps && h.lazy != 0;
        if (lane == 0) aims[place * 2 + z].least = idle ? -INFINITY : goal - 0.25f * h.eps;
        if (r <= 2 || idle) continue;
"""),
])
edit('gpu/src/wave.metal',[("    uint turn;              // goes up whenever a layer is gone through\n","    uint turn;              // goes up whenever a layer is gone through\n    uint lazy;              // (for trying out)\n")])
edit('gpu/src/wave.rs',[("    jmax: u32,\n    turn: u32,\n}\n","    jmax: u32,\n    turn: u32,\n    lazy: u32,\n}\n"),
("            cols: std::env::var(","            lazy: std::env::var(\"WAVE_LAZY\").map_or(1, |v| v.parse().unwrap()),\n            cols: std::env::var("),
(".map_or(8, |v| v.parse().unwrap()),\n            tell",".map_or(2, |v| v.parse().unwrap()),\n            tell")])
p='bot/src/mill/wave.rs'; s=open(p).read()
a=s.index("        for r in (2..=depth).rev() {\n            let l = gpu.wave_begin(r);"); b=s.index("        idle = if went.cells")
body=s[a:b]
body=body.replace("        for r in (2..=depth).rev() {\n            let l = gpu.wave_begin(r);\n            went.gpu_ms += gpu.wave_run(&l)?;\n","""        // Down through the ticks and back up, and what is below a tick more than once before that goes on: what it asks for is to be
        // known as well as it wants it.
        let mut left = vec![1u32; depth as usize + 1];
        let mut r = depth;
        loop {
            let l = gpu.wave_begin(r);
            went.gpu_ms += gpu.wave_run(&l)?;
""")
end="""        let l: Vec<u32> = (2..=depth).flat_map(|r| gpu.wave_up(r)).collect();
        went.gpu_ms += gpu.wave_run(&l)?;
"""
assert body.count(end)==1
i=body.index(end); j=body.rindex("        }\n",0,i)   # end of for
body=body[:j]+"""            left[r as usize] -= 1;
            if r > 2 && n[1] > 0 {
                r -= 1;
                left[r as usize] = if r == 2 { rounds[0] } else { rounds[1] };
                continue;
            }
            let mut none = n[1] == 0;
            while r <= depth {
                if !none {
                    let l = gpu.wave_up(r);
                    went.gpu_ms += gpu.wave_run(&l)?;
                }
                if left[r as usize] > 0 && !none {
                    break;
                }
                none = false;
                r += 1;
            }
            if r > depth {
                break;
            }
        }
"""+body[i+len(end):]
s=s[:a]+body+s[b:]
k="    // (waves in a row in which nothing was played"
s=s.replace(k,"    // (how often what is asked for is gone through before the tick above goes on: with two ticks to go, and with more)\n    let rounds: Vec<u32> = std::env::var(\"WAVE_ROUNDS\").unwrap_or(\"6,3\".into()).split(',').map(|v| v.parse().unwrap()).collect();\n"+k)
open(p,'w').write(s)
