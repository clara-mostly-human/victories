# mkpatch.py OLD NEW FILES...: a patch for `git apply` / `patch -p1` of FILES (paths from the repository's top)
import sys,difflib
o,n,*fs=sys.argv[1:]
for f in fs:
    a,b=[open(d+'/'+f).read().splitlines(True) for d in (o,n)]
    sys.stdout.writelines(difflib.unified_diff(a,b,'a/'+f,'b/'+f))
