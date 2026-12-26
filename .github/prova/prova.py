import ctypes, os, subprocess, sys, time, zipfile, struct, math, zlib
from ctypes import wintypes as W
u=ctypes.windll.user32; u.SetProcessDpiAwarenessContext(ctypes.c_void_p(-4))
u.FindWindowW.restype=W.HWND; u.GetForegroundWindow.restype=W.HWND
root=os.getcwd(); out=os.path.join(root,'esiti'); os.makedirs(out,exist_ok=True)
log=open(os.path.join(out,'log.txt'),'w',encoding='utf8')
def say(*a):
    s=' '.join(map(str,a)); print(s,flush=True); log.write(s+'\n'); log.flush()
exe=os.path.join(root,'target','fast','smooth.exe')
d=r'C:\prova'; os.makedirs(d,exist_ok=True)
home=r'C:\casa'; os.makedirs(home,exist_ok=True)
open(home+r'\config.toml','w').write('[general]\nlanguage = "it"\nwelcomed = true\nreplace_taskbar = false\nupdates = false\n')
os.environ['SMOOTH_HOME']=home
def png(p,w,h,f,alpha=False):
    raw=b''.join(b'\0'+b''.join(bytes(f(x,y)) for x in range(w)) for y in range(h))
    c=lambda t,b:struct.pack('>I',len(b))+t+b+struct.pack('>I',zlib.crc32(t+b))
    open(p,'wb').write(b'\x89PNG\r\n\x1a\n'+c(b'IHDR',struct.pack('>IIBBBBB',w,h,8,6 if alpha else 2,0,0,0))+c(b'IDAT',zlib.compress(raw))+c(b'IEND',b''))
F=lambda n:os.path.join(d,n)

import shutil, re, json, urllib.request
for f in os.listdir('.github/prova/f'): shutil.copy('.github/prova/f/'+f,F(f))
open(F('dati.csv'),'w',encoding='utf8').write('Nome;Città;Importo;Nota\n'+''.join(f'Cliente {i};{["Bologna","Milano","Roma"][i%3]};{(i*7919)%1000},{i%100:02d};"nota; con punto e virgola {i}"\n' for i in range(300)))
open(F('LEGGIMI.md'),'w',encoding='utf8').write("""---
tipo: prova
---
# Titolo principale

Un paragrafo con **grassetto**, *corsivo*, `codice` e un [link](https://example.com). Perché così è più leggibile: il testo va a capo da solo quando la riga è troppo lunga per la finestra.

## Elenco

- primo punto
  - sotto punto
- secondo punto con testo abbastanza lungo da andare a capo e mostrare se il rientro della seconda riga è corretto
- [x] fatto
- [ ] da fare

1. uno
2. due

| Voce | Descrizione | Prezzo |
|------|-------------|-------:|
| Sito | Realizzazione completa del sito con **tema** su misura e manutenzione | 1.200 |
| SEO | Analisi | 300 |

```php
<?php
function saluta($nome) {
    return "Ciao {$nome}";
}
```

> Una citazione su cui riflettere.

---

### Fine
""")
png(F('foto 1.png'),300,200,lambda x,y:(x*255//300,90,140)); png(F('foto 2.png'),300,200,lambda x,y:(40,x*255//300,140)); png(F('foto 10.png'),300,200,lambda x,y:(40,90,x*255//300))
os.makedirs(F('cartella'),exist_ok=True)
for i in (1,2,3): open(F(f'cartella\\n{i}.txt'),'w').write(f'file {i}')
def shot(n):
    ps=f"Add-Type -AssemblyName System.Windows.Forms,System.Drawing;$b=[System.Windows.Forms.SystemInformation]::VirtualScreen;$i=New-Object System.Drawing.Bitmap $b.Width,$b.Height;$g=[System.Drawing.Graphics]::FromImage($i);$g.CopyFromScreen($b.X,$b.Y,0,0,$i.Size);$i.Save('{os.path.join(out,n)}.png')"
    subprocess.run(['powershell','-NoProfile','-Command',ps])
def win():
    h=u.FindWindowW('SmoothLook',None)
    if not h or not u.IsWindowVisible(h): return None
    b=ctypes.create_unicode_buffer(300); u.GetWindowTextW(h,b,300); r=W.RECT(); u.GetWindowRect(h,ctypes.byref(r))
    return b.value,(r.left,r.top,r.right,r.bottom)
def until(f,t=6):
    e=time.time()+t
    while time.time()<e:
        if f(): return True
        time.sleep(.02)
    return False

def click(x,y): u.SetCursorPos(x,y); time.sleep(.1); u.mouse_event(2,0,0,0,0); u.mouse_event(4,0,0,0,0); time.sleep(.1)
def key(v,hold=.05):
    u.keybd_event(v,0,0,0); time.sleep(hold); u.keybd_event(v,0,2,0); time.sleep(.05)
def fg():
    h=u.GetForegroundWindow(); b=ctypes.create_unicode_buffer(100); u.GetClassNameW(h,b,100); return b.value
class G(ctypes.Structure): _fields_=[('cb',W.DWORD),('fl',W.DWORD),('a',W.HWND),('f',W.HWND),('c',W.HWND),('m',W.HWND),('s',W.HWND),('ca',W.HWND),('r',W.RECT)]
def foc():
    g=G(); g.cb=ctypes.sizeof(g); u.GetGUIThreadInfo(u.GetWindowThreadProcessId(u.GetForegroundWindow(),None),ctypes.byref(g)); b=ctypes.create_unicode_buffer(100); u.GetClassNameW(g.f,b,100); return b.value

def wheel(n): u.mouse_event(0x800,0,0,ctypes.c_ulong(n*120&0xffffffff),0); time.sleep(.6)
def apri(n):
    t=time.time(); p=subprocess.Popen([exe,'--look',F(n)]); ok=until(win); say('APRE',n,ok,f'{time.time()-t:.2f}s',win()); time.sleep(2.2); return p
def chiudi(p,n):
    subprocess.run([exe,'--look',F(n)],timeout=20); g=until(lambda:not win())
    try: c=p.wait(5)
    except Exception: c='VIVO'; p.kill()
    say('  chiude',g,c)
p=apri('presentazione.pptx'); shot('a1'); r=win()[1]; u.SetCursorPos((r[0]+r[2])//2+60,(r[1]+r[3])//2)
for i in range(4): wheel(-1); shot(f'a{i+2}')
click(r[0]+70,r[3]-60); time.sleep(.8); shot('a6'); chiudi(p,'presentazione.pptx')
for n in ('Focus','Candy','Portfolio'):
    p=apri(n+'.pptx'); shot('b '+n); r=win()[1]; u.SetCursorPos((r[0]+r[2])//2+60,(r[1]+r[3])//2); wheel(-1); shot('b '+n+' 2'); chiudi(p,n+'.pptx')
p=apri('grafici.pptx'); shot('g1'); r=win()[1]; u.SetCursorPos((r[0]+r[2])//2+60,(r[1]+r[3])//2); wheel(-1); shot('g2'); wheel(-1); shot('g3'); chiudi(p,'grafici.pptx')
p=apri('dati.csv'); shot('c1'); r=win()[1]; click(r[0]+300,r[1]+70); time.sleep(.4); shot('c2'); u.SetCursorPos(r[0]+300,r[1]+300); wheel(-5); shot('c3'); chiudi(p,'dati.csv')
p=apri('LEGGIMI.md'); shot('d1'); r=win()[1]; u.SetCursorPos(r[0]+300,r[1]+300); wheel(-8); shot('d2'); chiudi(p,'LEGGIMI.md')
# frecce
main=subprocess.Popen([exe]); time.sleep(4)
subprocess.Popen(['explorer','/select,',F('foto 1.png')]); time.sleep(5); subprocess.run([exe,'--quit']) if False else None
cab=u.FindWindowW('CabinetWClass',None); u.keybd_event(0x12,0,0,0); u.SetForegroundWindow(cab); u.keybd_event(0x12,0,2,0); time.sleep(1); say('fuoco',fg(),foc())
r=W.RECT(); u.GetWindowRect(cab,ctypes.byref(r))
if foc()!='DirectUIHWND': click(r.right-60,r.bottom-60); say('fuoco',foc())
[key(ord(c)) for c in 'FOTO']; time.sleep(1.5)
key(0x20); say('SPAZIO',until(win),win()); time.sleep(1); key(0x28); time.sleep(1.2); say('freccia da Esplora file',win(),fg())
key(9); time.sleep(.8); say('TAB davanti',fg())
for k,n in ((0x27,'destra'),(0x27,'destra'),(0x25,'sinistra'),(0x25,'sinistra'),(0x25,'sinistra')): key(k); time.sleep(1.2); say(n,win())
r=win()[1]; b=lambda i:(r[2]-6-36*(5-i)+18,r[1]+26)
click(*b(1)); time.sleep(1.2); say('pulsante avanti',win()); r=win()[1]; click(*b(0)); time.sleep(1.2); say('pulsante indietro',win())
key(0x1B); say('ESC',until(lambda:not win())); time.sleep(.5); say('davanti dopo',fg(),foc())
subprocess.run([exe,'--look',F('cartella')],timeout=1) if False else subprocess.Popen([exe,'--look',F('cartella')]); until(win); time.sleep(1.5); r=win()[1]
click(r[0]+100,r[1]+52+12+45); time.sleep(1.5); say('clic su n2 in cartella',win(),fg()); key(0x27); time.sleep(1); say('destra',win()); key(8); time.sleep(1); say('indietro alla cartella',win()); key(0x28); key(0x0D); time.sleep(1); say('giu+invio',win()); shot('e1'); key(0x20); say('chiude',until(lambda:not win()))
subprocess.run([exe,'--quit']); until(lambda:main.poll() is not None,10)
# file manager
ak=r'C:\arke.exe'; urllib.request.urlretrieve('https://github.com/Koimsurai/Arke/releases/latest/download/arke.exe',ak)
subprocess.Popen([ak,d]); time.sleep(10)
def cfg(x): open(home+r'\config.toml','w').write('[general]\nlanguage = "it"\nwelcomed = true\nreplace_taskbar = false\nupdates = false\n[bar]\npins = ["Microsoft.Windows.Explorer"]\n'+x)
cfg(''); m=subprocess.Popen([exe]); time.sleep(6); shot('f1 separati')
subprocess.run([sys.executable,'-m','pip','install','-q','uiautomation'])
def ui(nome,destro=False):
    c='''import uiautomation as a,sys
w=[c for c in a.GetRootControl().GetChildren() if c.ClassName=="SmoothShell"]
for r in w:
    for c,_ in a.WalkControl(r,maxDepth=6):
        if c.Name.startswith(sys.argv[1]): q=c.BoundingRectangle; print((q.left+q.right)//2,(q.top+q.bottom)//2); sys.exit()
'''
    o=subprocess.run([sys.executable,'-c',c,nome],capture_output=True,text=True); say('ui',nome,o.stdout.strip(),o.stderr.strip()[-300:])
    if o.stdout.strip():
        x,y=map(int,o.stdout.split()); u.SetCursorPos(x,y); time.sleep(.3)
        f=(8,16) if destro else (2,4); u.mouse_event(f[0],0,0,0,0); u.mouse_event(f[1],0,0,0,0); time.sleep(1.5)
ui('arke',True) ; ui('Arke',True); shot('h1 menu'); ui('Usa come file manager'); time.sleep(2); shot('h2 dopo'); say('config',open(home+r'\config.toml',encoding='utf8').read()[-500:]); subprocess.run([exe,'--quit']); until(lambda:m.poll() is not None,10)
cfg('[bar.files]\nid = \'C:\\arke.exe\'\nname = "Arke"\nprogram = \'C:\\arke.exe\'\n'); m=subprocess.Popen([exe]); time.sleep(6); shot('f2 uniti')
p=subprocess.Popen([exe,'--look',F('foto 2.png')]); until(win); time.sleep(1); r=win()[1]; click(*b(3)); time.sleep(4); say('mostra nella cartella: davanti',fg()); shot('f3 arke')
subprocess.run([exe,'--quit']); say('config dopo',open(home+r'\config.toml',encoding='utf8').read()[-700:])
c=home+r'\crash.txt'
if os.path.exists(c): say('CRASH',open(c,encoding='utf8').read()[:3000])
subprocess.run([exe,'--render','settings-bar',os.path.join(out,'imp.png'),'it'])
