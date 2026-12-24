import array,sys
a=array.array('f'); a.frombytes(open(sys.argv[1],'rb').read()); open(sys.argv[2],'wb').write(bytes(int(x) for x in a))
