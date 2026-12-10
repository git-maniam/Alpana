import sys, os, math, io, random
sys.path.insert(0,os.path.dirname(os.path.abspath(__file__)))
import cairo, kolam as kolam3, numpy as np
from PIL import Image, ImageFilter
OUT=os.path.join(os.path.dirname(os.path.abspath(__file__)),'..')
os.makedirs(OUT+'/AppIcon.iconset',exist_ok=True); os.makedirs(OUT+'/AppIcon-legacy.iconset',exist_ok=True)
def layer(S,part,simple,legacy):
    s=cairo.ImageSurface(cairo.FORMAT_ARGB32,S,S); c=cairo.Context(s); c.scale(S/1024,S/1024)
    if part=='fg':
        # fg only: draw kolam without bg
        kolam3.draw(c,simple=simple,legacy=legacy,part='fg')
    else: kolam3.draw(c,simple=simple,legacy=legacy,part='bg')
    buf=io.BytesIO(); s.write_to_png(buf); return Image.open(io.BytesIO(buf.getvalue())).convert('RGBA')
def shape_mask(S,legacy):
    s=cairo.ImageSurface(cairo.FORMAT_ARGB32,S,S); c=cairo.Context(s); c.scale(S/1024,S/1024)
    kolam3.background(c,legacy); buf=io.BytesIO(); s.write_to_png(buf)
    return Image.open(io.BytesIO(buf.getvalue())).split()[3]
def render(S,legacy=False,texture=True):
    simple = S<=64
    bg=layer(S,'bg',simple,legacy); fg=layer(S,'fg',simple,legacy)
    if texture and S>=256:
        rng=np.random.default_rng(7)
        a=np.array(fg).astype(np.float32)
        al=a[...,3]/255.0
        noise=rng.random(al.shape)
        # powdery: vary alpha inside strokes
        al=al*(0.78+0.22*noise)
        # specks scattered just outside strokes (rice flour dust)
        m=Image.fromarray((np.array(fg)[...,3]).astype(np.uint8)).filter(ImageFilter.MaxFilter(int(S/170)*2+1))
        halo=np.array(m)/255.0
        speck=(rng.random(al.shape)>0.985)*halo*0.55
        al=np.clip(np.maximum(al,speck),0,1)
        # subtle earth grain on bg
        b=np.array(bg).astype(np.float32); g=(rng.random(al.shape)-0.5)*10
        for ch in range(3): b[...,ch]=np.clip(b[...,ch]+g,0,255)
        bg=Image.fromarray(b.astype(np.uint8),'RGBA')
        rgb=np.array(fg)[...,:3]; wh=np.array([0xFB,0xF8,0xF1],dtype=np.uint8)
        # keep vermilion where present
        fga=np.dstack([np.where(al[...,None]>0, rgb, wh), (al*255).astype(np.uint8)])
        fg=Image.fromarray(fga.astype(np.uint8),'RGBA')
        # clip to shape
        fg.putalpha(Image.fromarray(np.minimum(np.array(fg.split()[3]),np.array(shape_mask(S,legacy))).astype(np.uint8)))
    img=Image.alpha_composite(bg,fg)
    if not legacy and S>=128:
        # macOS-style drop shadow below the squircle
        sh=Image.new('RGBA',(S,S),(0,0,0,0)); m=shape_mask(S,legacy)
        sh.putalpha(m.point(lambda v:int(v*0.45)))
        sh=sh.transform((S,S),Image.AFFINE,(1,0,0,0,1,-int(S*0.012))).filter(ImageFilter.GaussianBlur(S*0.012))
        img=Image.alpha_composite(sh,img)
    return img
sizes=[16,32,128,256,512]
for legacy,d in ((False,'AppIcon.iconset'),(True,'AppIcon-legacy.iconset')):
    for s in sizes:
        render(s,legacy).save(f'{OUT}/{d}/icon_{s}x{s}.png')
        render(s*2,legacy).save(f'{OUT}/{d}/icon_{s}x{s}@2x.png')
render(1024).save(OUT+'/AppIcon-1024.png')
render(1024,legacy=True).save(OUT+'/AppIcon-legacy-1024.png')
# ICNS via Pillow (contains 16..1024)
for legacy,name in ((False,'AppIcon.icns'),(True,'AppIcon-legacy.icns')):
    im=render(1024,legacy)
    im.save(f'{OUT}/{name}',format='ICNS',append_images=[render(s,legacy) for s in (16,32,64,128,256,512)])
# SVG master (vector, no texture)
for legacy,name in ((False,'AppIcon.svg'),(True,'AppIcon-legacy.svg')):
    sv=cairo.SVGSurface(f'{OUT}/{name}',1024,1024); c=cairo.Context(sv); kolam3.draw(c,legacy=legacy); sv.finish()
sv=cairo.SVGSurface(f'{OUT}/AppIcon-small.svg',1024,1024); c=cairo.Context(sv); kolam3.draw(c,simple=True); sv.finish()
print('ok')
