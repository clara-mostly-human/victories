import sys,os
os.chdir(sys.argv[1])
def sub(p,*ab):
    s=open(p).read()
    for a,b in ab:
        assert s.count(a)==1,(p,a,s.count(a)); s=s.replace(a,b)
    open(p,'w').write(s)
sub('src/shim.m',
('    NSMutableArray<id<MTLCommandBuffer>>* past; ','    NSMutableArray<NSArray<id<MTLCommandBuffer>>*>* parts;  // what each of `out` handed over before its last command buffer (`gm_wave`)\n    NSMutableArray<NSArray<id<MTLCommandBuffer>>*>* past; '),
('        g->out = [NSMutableArray new];\n','        g->out = [NSMutableArray new];\n        g->parts = [NSMutableArray new];\n'),
('        g->places[g->out.count] = place;\n        [g->out addObject:cb];\n    }\n}\n// A wave (ocean.rs)','        g->places[g->out.count] = place;\n        [g->out addObject:cb];\n        [g->parts addObject:@[]];\n    }\n}\n// A wave (ocean.rs)'),
('''            wave_steps(g, cb, ask, len, level_at, s + at, to - at, counts);
            [cb encodeSignalEvent:g->early value:++g->earlier];
''','''            wave_steps(g, cb, ask, len, level_at, s + at, to - at, counts);
            [cb encodeSignalEvent:g->early value:++g->earlier];
            // (a command buffer of its own: what one raises in its middle is seen only when all of it is over)
            [cb commit];
            [parts addObject:cb];
            cb = [g->queue commandBufferWithUnretainedReferences];
'''),
('        g->mark = mark > 0;\n','        NSMutableArray* parts = [NSMutableArray new];\n        g->mark = mark > 0;\n'),
('''        [cb commit];
        g->places[g->out.count] = place;
        [g->out addObject:cb];
    }
}
// For measuring, with nothing out: the same, each step''','''        [cb commit];
        g->places[g->out.count] = place;
        [g->out addObject:cb];
        [g->parts addObject:parts];
    }
}
// For measuring, with nothing out: the same, each step'''),
('''    id<MTLCommandBuffer> cb = oldest(g);
    if (g->ahead) {
        taken(g);
    } else {
        [g->out removeObjectAtIndex:0];
''','''    id<MTLCommandBuffer> cb = oldest(g);
    NSArray<id<MTLCommandBuffer>>* parts = @[];
    if (g->ahead) {
        taken(g);
    } else {
        parts = g->parts[0];
        [g->parts removeObjectAtIndex:0];
        [g->out removeObjectAtIndex:0];
'''),
('''    if (cb.status == MTLCommandBufferStatusError) {
        fprintf(stderr, "gpu search: %s\\n", cb.error.description.UTF8String);
        return -1;
    }
    g->seen = cb;
    [g->past addObject:cb];
''','''    for (id<MTLCommandBuffer> c in parts = [parts arrayByAddingObject:cb])
        if (c.status == MTLCommandBufferStatusError) {
            fprintf(stderr, "gpu search: %s\\n", c.error.description.UTF8String);
            return -1;
        }
    g->seen = cb;
    [g->past addObject:parts];
'''),
('''        for (id<MTLCommandBuffer> cb in g->past) {
            if (wait) [cb waitUntilCompleted];
            else if (cb.status < MTLCommandBufferStatusCompleted) break;
            ++*n;
            double from = cb.GPUStartTime > g->last ? cb.GPUStartTime : g->last;
            if (cb.GPUEndTime <= from) continue;
            sum += cb.GPUEndTime - from;
            g->last = cb.GPUEndTime;
        }
''','''        for (NSArray<id<MTLCommandBuffer>>* parts in g->past) {
            if (wait) [parts.lastObject waitUntilCompleted];
            else if (parts.lastObject.status < MTLCommandBufferStatusCompleted) break;
            ++*n;
            for (id<MTLCommandBuffer> cb in parts) {
                double from = cb.GPUStartTime > g->last ? cb.GPUStartTime : g->last;
                if (cb.GPUEndTime <= from) continue;
                sum += cb.GPUEndTime - from;
                g->last = cb.GPUEndTime;
            }
        }
'''))
