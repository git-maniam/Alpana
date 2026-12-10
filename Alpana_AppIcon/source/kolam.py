import cairo, math
N=8
WHITE=(0xFB/255,0xF8/255,0xF1/255); VERM=(0xC8/255,0x37/255,0x2D/255)
def P(r,a): return (r*math.cos(a), r*math.sin(a))
def circ3(p1,p2,p3):
    (x1,y1),(x2,y2),(x3,y3)=p1,p2,p3
    d=2*(x1*(y2-y3)+x2*(y3-y1)+x3*(y1-y2))
    ux=((x1*x1+y1*y1)*(y2-y3)+(x2*x2+y2*y2)*(y3-y1)+(x3*x3+y3*y3)*(y1-y2))/d
    uy=((x1*x1+y1*y1)*(x3-x2)+(x2*x2+y2*y2)*(x1-x3)+(x3*x3+y3*y3)*(x2-x1))/d
    return ux,uy,math.hypot(x1-ux,y1-uy)
def arc3(ctx,p1,pm,p2):
    cx,cy,r=circ3(p1,pm,p2)
    a1=math.atan2(p1[1]-cy,p1[0]-cx); am=math.atan2(pm[1]-cy,pm[0]-cx); a2=math.atan2(p2[1]-cy,p2[0]-cx)
    # choose direction passing through am
    def norm(x): 
        while x<0: x+=2*math.pi
        while x>=2*math.pi: x-=2*math.pi
        return x
    if norm(am-a1) < norm(a2-a1): ctx.arc(cx,cy,r,a1,a1+norm(a2-a1))
    else: ctx.arc_negative(cx,cy,r,a1,a1-norm(a1-a2))
def flame(ctx,a,b,T,w):
    ctx.new_sub_path(); ctx.move_to(*P(b,a))
    for sgn in (-1,1):
        L=T-b
        c1=P(b+0.42*L,a+sgn*w); c2=P(b+0.86*L,a+sgn*w*0.30)
        if sgn==-1: ctx.curve_to(*c1,*c2,*P(T,a))
        else:
            c1=P(b+0.86*L,a+sgn*w*0.30); c2=P(b+0.42*L,a+sgn*w)
            ctx.curve_to(*c1,*c2,*P(b,a))
def lens(ctx,a,b,T,h):
    B=P(b,a); Tp=P(T,a)
    mx,my=(B[0]+Tp[0])/2,(B[1]+Tp[1])/2
    nx,ny=-math.sin(a),math.cos(a)
    ctx.new_sub_path()
    arc3(ctx,B,(mx+nx*h,my+ny*h),Tp)
    arc3(ctx,Tp,(mx-nx*h,my-ny*h),B)
def background(ctx,legacy=False):
    ctx.new_path()
    if legacy: ctx.arc(512,512,440,0,2*math.pi)
    else:
        x,y,w,h,rad=100,100,824,824,185
        ctx.arc(x+w-rad,y+rad,rad,-math.pi/2,0);ctx.arc(x+w-rad,y+h-rad,rad,0,math.pi/2)
        ctx.arc(x+rad,y+h-rad,rad,math.pi/2,math.pi);ctx.arc(x+rad,y+rad,rad,math.pi,1.5*math.pi);ctx.close_path()
    g=cairo.RadialGradient(512,450,40,512,512,640)
    g.add_color_stop_rgb(0,0x47/255,0x39/255,0x30/255)
    g.add_color_stop_rgb(1,0x1f/255,0x19/255,0x16/255)
    ctx.set_source(g); ctx.fill()
PARAMS=dict(layers=[(392,66,98),(330,96,74),(268,126,50)], lw=11, dots=True, ring=True, bindu=15)
SIMPLE=dict(clear=78, layers=[(392,70,98),(262,128,50)], lw=30, gap=10, dots=False, ring=False, bindu=36)
def draw(ctx,simple=False,legacy=False,part='all'):
    p=SIMPLE if simple else PARAMS
    if part in ('all','bg'): background(ctx,legacy)
    if part=='bg': return
    ctx.save(); ctx.translate(512,512)
    if legacy: ctx.scale(1.06,1.06)
    ctx.set_line_cap(cairo.LINE_CAP_ROUND); ctx.set_line_join(cairo.LINE_JOIN_ROUND)
    ctx.push_group()
    ctx.new_path()
    for (T,b,h) in p['layers']:
        for i in range(N):
            lens(ctx,2*math.pi*i/N-math.pi/2,b,T,h)
    ctx.set_source_rgb(*WHITE); ctx.set_line_width(p['lw']); ctx.stroke()
    ctx.set_operator(cairo.OPERATOR_CLEAR); ctx.new_path(); ctx.arc(0,0,p.get('clear',64),0,2*math.pi); ctx.fill()
    ctx.set_operator(cairo.OPERATOR_OVER)
    ctx.pop_group_to_source(); ctx.paint(); ctx.set_source_rgb(*WHITE)
    ctx.set_source_rgb(*WHITE)
    if p['dots']:
        ctx.new_path()
        for i in range(N):
            a=2*math.pi*i/N-math.pi/2+math.pi/N
            ctx.new_sub_path(); ctx.arc(*P(345,a),9.5,0,2*math.pi)
        ctx.fill()
    if p['ring']:
        ctx.new_path()
        for i in range(N):
            a=2*math.pi*i/N-math.pi/2+math.pi/N
            lens(ctx,a,20,52,11)
        ctx.set_line_width(p['lw']*0.75); ctx.stroke()
    if False:
        pass
    ctx.new_path(); ctx.set_source_rgb(*VERM); ctx.arc(0,0,p['bindu'],0,2*math.pi); ctx.fill()
    ctx.restore()
