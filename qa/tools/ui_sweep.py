#!/usr/bin/env python3
"""Real-UI palette sweep: arm each palette checkbox, click the canvas, check element count and validity."""
import subprocess, sys, re, time, os
T='/private/tmp/claude-501/s/898276431842/scratchpad/tools'
sys.path.insert(0,T)
import drop
M=T+'/mouse/mouse'
def osa(s): return subprocess.run(["osascript","-e",s],capture_output=True,text=True,timeout=120)
def win():
    r=osa('tell application "System Events" to tell (first process whose name is "Alpana") to get {position, size} of window 1').stdout
    n=[int(x) for x in re.findall(r'-?\d+',r)]
    return n[:4]
def palette_names(c):
    names=[]; on=False
    for it in c:
        if it.startswith('text field Search'): on=True; continue
        if on:
            m=re.match(r'^checkbox (.*?) of .* of window',it)
            if m: names.append(m.group(1))
            elif re.match(r'^(static text|text field|slider)',it) and names and 'Search' not in it: pass
    return names
def count(c):
    for i in c:
        m=re.match(r'^static text (\d+) elements?',i)
        if m: return int(m.group(1))
    return None
def valid(c):
    return any(i.startswith('button Valid') for i in c)
def launch(path):
    subprocess.run(['pkill','-x','Alpana']); time.sleep(0.8)
    subprocess.Popen(['/Users/rsmaniam/Projects/Alpana/target/debug/Alpana',path],stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
    time.sleep(5)
    osa('tell application "System Events" to tell (first process whose name is "Alpana") to set frontmost to true')
    time.sleep(0.5)
SKIP={'Element','Diagram','Select (V)','Hand (H)','Draw Process','Draw Arrow','Zoom out','Zoom in','Zoom to Fit ⇧⌘1','Arrow','Open line','Dotted arrow','Dotted line','Thick arrow','Thick line','Invisible','Circle end','Cross end','Bidirectional arrow','Bidirectional circle','Bidirectional cross','Shapes','Layers','Canvas','Code','Appearance','Minimap','Snap to grid','Palette','Inspector','Auto-Adjust','Redraw Canvas'}
def run(path,chunk=14,start=0,stop=999):
    launch(path)
    c=drop.contents()
    names=[n for n in palette_names(c) if n not in SKIP and not n.startswith(('Undo','Redo','New Diagram','Draw '))]
    print(len(names),"palette items",flush=True)
    names=names[start:stop]
    bad=[]
    xs=[320,420,650,740]; ys=[170,250,520,580]
    spots=[(x,y) for y in ys for x in xs]
    for ci in range(0,len(names),chunk):
        if ci: launch(path)
        x0,y0,w,h=win()
        for k,name in enumerate(names[ci:ci+chunk]):
            c=drop.contents(); before=count(c)
            ref=None
            for it in c:
                m=re.match(r'^checkbox (.*?) of (.*) of window .*$', it)
                if m and m.group(1)==name: ref=f'checkbox "{name}" of {m.group(2)} of window 1'; break
            if not ref: bad.append((name,'not found')); print(name,'NOT FOUND',flush=True); continue
            r=osa(f'tell application "System Events" to tell (first process whose name is "Alpana") to click {ref}')
            if r.returncode: bad.append((name,'cannot arm')); print(name,'cannot arm',flush=True); continue
            time.sleep(0.25)
            sx,sy=spots[k%len(spots)]
            subprocess.run([M,'click',str(x0+sx),str(y0+sy)]); time.sleep(0.6)
            c2=drop.contents(); after=count(c2); ok=valid(c2)
            flag=''
            if after is None or before is None or after<=before: flag+=f' count {before}->{after}'
            if not ok: flag+=' INVALID'
            print(f'{name:34} {before}->{after} {"valid" if ok else "INVALID"}{flag and "  <<<"+flag}',flush=True)
            if flag: bad.append((name,flag))
            osa('tell application "System Events" to key code 53'); time.sleep(0.15)
    print("BAD:",bad,flush=True)
if __name__=="__main__":
    run(sys.argv[1], start=int(sys.argv[2]) if len(sys.argv)>2 else 0, stop=int(sys.argv[3]) if len(sys.argv)>3 else 999)
