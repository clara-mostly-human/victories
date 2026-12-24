Both columns-21, both on the same 1,512,503 repaired positions (2,300 self-play games at 3,200 lines, no exact answers).
columns-steps-plain.json   512x256, started from columns-night-exact, 60,000 batches with the better steps. Moves loss on unseen lessons 1.5466.
columns-1024-plain.json    1024x512, started from the untaught 1024x512 net, 60,000 batches with the old steps. Moves loss 1.5434.
On the same unseen lessons: untaught 1.60, columns-night-exact 1.5630, columns-repaired-plain 1.5537, columns-repaired-exact 1.5561.
