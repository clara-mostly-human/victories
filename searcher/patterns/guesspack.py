"""guesspack.py BASE OUT: BASE-weapon.txt, BASE-go.txt and BASE-aim.txt (guess.py) as `Guess::read` has them (MAP.guess in the folder of the tables)."""
import subprocess, struct, sys, os
here, parts = os.path.dirname(os.path.abspath(__file__)), []
for name in ("weapon", "go", "aim"):
    subprocess.run([sys.executable, here + "/pack.py", f"{sys.argv[1]}-{name}.txt", sys.argv[2] + ".part"], check=True)
    parts.append(open(sys.argv[2] + ".part", "rb").read())
os.remove(sys.argv[2] + ".part")
open(sys.argv[2], "wb").write(struct.pack("<3I", *map(len, parts)) + b"".join(parts))
