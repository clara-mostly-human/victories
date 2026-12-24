#!/bin/bash
set -e; cd "$(dirname "$0")/src/lessonscpu"; RUSTFLAGS="-C target-cpu=native" cargo build --release; cp target/release/lessonscpu ../../; echo built
