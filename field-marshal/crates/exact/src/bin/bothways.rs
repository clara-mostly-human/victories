//! `bothways FOLDER MAP ENGINE OUT [PUSH | health DIR]`: writes MAP.settled and MAP.pads of a folder of the layers into the folder OUT with both fighters treated
//! alike (`Settled::both_ways`): equal places are level. "mean" and "running" of MAP.habits.json have to be made alike beside it. With PUSH only MAP.cooling
//! (`Cooling`), from the files in that folder: MAP-push-SIDE-0.add.gz, and MAP-push-SIDE-K.diff.gz with the change from one wait to the next.
//! With health DIR only MAP.health (`Healths`), from the Air's files there.

use std::io::Write;
use std::process::Command;
use victris_engine::cooling::{Cooling, WAITS};
use victris_engine::Engine;
use victris_exact::layers::Layers;

fn main() -> Result<(), String> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let [folder, map, engine, out, push @ ..] = &a[..] else { return Err("bothways FOLDER MAP ENGINE OUT [PUSH]".into()) };
    let l = Layers::open(&Engine::shipped(engine), folder, map, 6)?;
    let write = |end: &str, b: &dyn Fn(&mut dyn Write) -> std::io::Result<()>| {
        std::fs::File::create(format!("{out}/{map}{end}")).and_then(|f| b(&mut std::io::BufWriter::new(f))).map_err(|e| format!("{end}: {e}"))
    };
    if let [what, dir] = push {
        if what != "health" {
            return Err(format!("{what}?"));
        }
        let file = |x: f32, y: f32, pads: &str| -> Result<Vec<u8>, String> {
            let name = format!("{dir}/{x},{y}-{pads}.gz");
            let out = Command::new("gzip").args(["-dc", &name]).output().map_err(|e| e.to_string())?;
            if out.stdout.is_empty() { Err(format!("{name}: nothing in it")) } else { Ok(out.stdout) }
        };
        let all = victris_engine::healths::Healths::table(&l.e, l.o.c, &file)?;
        return write(".health", &|f| f.write_all(&all));
    }
    if let [push] = push {
        let mut of = [vec![0u8; 2 * l.o.c.places()], vec![0u8; 2 * l.o.c.places()]];
        let mut all = Vec::new();
        for wait in 0..WAITS {
            for (of, side) in of.iter_mut().zip(["ours", "theirs"]) {
                let name = format!("{push}/{map}-push-{side}-{wait}.{}.gz", if wait == 0 { "add" } else { "diff" });
                let more = Command::new("gzip").args(["-dc", &name]).output().map_err(|e| e.to_string())?.stdout;
                if more.len() != of.len() {
                    return Err(format!("{name}: {} bytes", more.len()));
                }
                of.iter_mut().zip(more).for_each(|(x, d)| *x = x.wrapping_add(d));
            }
            all.extend(Cooling::table(l.o.c, &of[0], &of[1]));
        }
        return write(".cooling", &|f| f.write_all(&all));
    }
    let settled = l.o.settled.both_ways(l.o.c);
    write(".settled", &|mut f| settled.pack(&mut f))?;
    match &l.o.pads {
        Some(p) => write(".pads", &|f| f.write_all(&p.both_ways(l.o.c))),
        None => Ok(()),
    }
}
