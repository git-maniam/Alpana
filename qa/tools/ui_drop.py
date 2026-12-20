#!/usr/bin/env python3
"""drop.py "<palette item>" x y : click a palette checkbox then the canvas at window-relative x,y."""
import subprocess, sys, re
def osa(script):
    return subprocess.run(["osascript","-e",script],capture_output=True,text=True,timeout=120)
def contents():
    r=osa('tell application "System Events" to tell (first process whose name is "Alpana") to get entire contents of window 1')
    return [x.strip() for x in r.stdout.split(", ")]
def ref_of(name):
    for it in contents():
        m=re.match(r'^checkbox (.*?) of (.*) of window .*$', it)
        if m and m.group(1)==name:
            return f'checkbox "{name}" of {m.group(2)} of window 1'
    return None
def drop(name,x,y):
    ref=ref_of(name)
    if not ref: return "NOT FOUND"
    r=osa(f'''tell application "System Events" to tell (first process whose name is "Alpana")
  set frontmost to true
  set p to position of window 1
  click {ref}
  delay 0.3
  click at {{(item 1 of p) + {x}, (item 2 of p) + {y}}}
  delay 0.4
  return "ok"
end tell''')
    return r.stdout.strip() or r.stderr.strip()
def status():
    c=contents()
    el=[i for i in c if re.match(r'^static text \d+ elements?',i)]
    v=[i for i in c if i.startswith('button Valid') or 'Invalid' in i or i.startswith('button ') and 'Mermaid' in i]
    return (el[0].split(' of ')[0] if el else '?'), (v[0].split(' of ')[0] if v else '?')
if __name__=="__main__":
    print(drop(sys.argv[1],int(sys.argv[2]),int(sys.argv[3])), status())
