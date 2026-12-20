import sys, zlib, struct
def read_png(p):
    d=open(p,'rb').read(); assert d[:8]==b'\x89PNG\r\n\x1a\n'
    i=8; idat=b''; 
    while i<len(d):
        n,=struct.unpack('>I',d[i:i+4]); t=d[i+4:i+8]; c=d[i+8:i+8+n]; i+=12+n
        if t==b'IHDR': w,h,bd,ct,_,_,il=struct.unpack('>IIBBBBB',c)
        elif t==b'IDAT': idat+=c
    assert bd==8 and il==0 and ct in (2,6)
    bpp=3 if ct==2 else 4; raw=zlib.decompress(idat); stride=w*bpp
    rows=[]; prev=bytearray(stride); pos=0
    for _ in range(h):
        f=raw[pos]; line=bytearray(raw[pos+1:pos+1+stride]); pos+=1+stride
        for x in range(stride):
            a=line[x-bpp] if x>=bpp else 0; b=prev[x]; c=prev[x-bpp] if x>=bpp else 0
            if f==1: line[x]=(line[x]+a)&255
            elif f==2: line[x]=(line[x]+b)&255
            elif f==3: line[x]=(line[x]+((a+b)>>1))&255
            elif f==4:
                pa=abs(b-c); pb=abs(a-c); pc=abs(a+b-2*c)
                pr=a if pa<=pb and pa<=pc else (b if pb<=pc else c)
                line[x]=(line[x]+pr)&255
        rows.append(line); prev=line
    # to RGB
    out=[]
    for r in rows:
        if bpp==4: out.append(bytes(v for i in range(0,len(r),4) for v in r[i:i+3]))
        else: out.append(bytes(r))
    return w,h,out
def shrink(w,h,rows,f):
    nw,nh=w//f,h//f; out=[]
    for y in range(nh):
        line=bytearray()
        for x in range(nw):
            for ch in range(3):
                s=0
                for dy in range(f):
                    r=rows[y*f+dy]
                    for dx in range(f): s+=r[(x*f+dx)*3+ch]
                line.append(s//(f*f))
        out.append(bytes(line))
    return nw,nh,out
def write_png(p,w,h,rows):
    raw=b''.join(b'\x00'+r for r in rows)
    def ch(t,c): return struct.pack('>I',len(c))+t+c+struct.pack('>I',zlib.crc32(t+c))
    open(p,'wb').write(b'\x89PNG\r\n\x1a\n'+ch(b'IHDR',struct.pack('>IIBBBBB',w,h,8,2,0,0,0))+ch(b'IDAT',zlib.compress(raw,6))+ch(b'IEND',b''))
out=sys.argv[1]; cols=int(sys.argv[2]); crop=sys.argv[3]; files=sys.argv[4:]
# crop = x0,y0,x1,y1 of the canvas area
x0,y0,x1,y1=map(int,crop.split(','))
tiles=[]
for f in files:
    w,h,rows=read_png(f)
    rows=[r[x0*3:x1*3] for r in rows[y0:y1]]
    tiles.append((x1-x0,y1-y0,rows))
tw,th=tiles[0][0],tiles[0][1]
nrows=(len(tiles)+cols-1)//cols
W,H=tw*cols,th*nrows
canvas=[bytearray(b'\xff'*(W*3)) for _ in range(H)]
for i,(w,h,rows) in enumerate(tiles):
    cx,cy=(i%cols)*tw,(i//cols)*th
    for y in range(min(h,th)):
        canvas[cy+y][cx*3:cx*3+w*3]=rows[y]
    for x in range(tw):  # grid line
        canvas[cy][(cx+x)*3:(cx+x)*3+3]=b'\xcc\xcc\xcc'
    for y in range(th): canvas[cy+y][cx*3:cx*3+3]=b'\xcc\xcc\xcc'
nw,nh,rows=shrink(W,H-H%2,[bytes(r) for r in canvas[:H-H%2]],2) if W%2==0 else (W,H,[bytes(r) for r in canvas])
write_png(out,nw,nh,rows)
print(out,nw,nh)
