import os,sys,time,math,struct,subprocess,array,glob
def node():
    for h in glob.glob('/sys/class/hidraw/hidraw*'):
        if '/usb' in os.path.realpath(h+'/device') and '0CE6' in open(h+'/device/uevent').read(): return '/dev/'+os.path.basename(h)
fd=os.open(node(),os.O_RDWR)
fw=None
def report(weak,strong,newer=True):
    r=bytearray(48); r[0]=2
    if weak or strong:
        r[1]|=0x02 if newer else 0x03
        if newer: r[39]|=0x04
        r[3]=weak; r[4]=strong
    return bytes(r)
import json
d=json.loads(subprocess.check_output(['pw-dump']))
n={o['info']['props'].get('media.class'):o['info']['props']['node.name'] for o in d if o['type'].endswith(':Node') and 'DualSense' in o['info']['props'].get('node.name','') and o['info']['props']['node.name'].startswith('alsa')}
RATE=48000
def tone(sec,amp=0.5,f=250):
    a=array.array('h')
    for i in range(int(sec*RATE)):
        v=int(32767*amp*math.sin(2*math.pi*f*i/RATE)); a.extend((0,0,v,v))
    return a.tobytes()
def level(raw,f=250):
    a=array.array('h'); a.frombytes(raw[:len(raw)//4*4]); x=a[0::2]; x=x[RATE//5:]
    w=RATE//10; best=[]
    for s in range(0,len(x)-w,w):
        c=sum(x[s+i]*math.cos(2*math.pi*f*i/RATE) for i in range(w)); q=sum(x[s+i]*math.sin(2*math.pi*f*i/RATE) for i in range(w))
        best.append(2*math.hypot(c,q)/w/32768)
    best.sort(); m=best[len(best)//2] if best else 0
    return 20*math.log10(m) if m>0 else -999
def rec(sec):
    p=subprocess.Popen(['pw-record','--target',n['Audio/Source'],'--rate',str(RATE),'--channels','2','--format','s16','--raw','-'],stdout=subprocess.PIPE,stderr=subprocess.DEVNULL)
    out=b''
    while len(out)<sec*RATE*4: out+=p.stdout.read(4096)
    p.terminate(); return out
def play(data):
    p=subprocess.Popen(['pw-play','--target',n['Audio/Sink'],'--rate',str(RATE),'--channels','4','--channel-map','FL,FR,RL,RR','--format','s16','--raw','-'],stdin=subprocess.PIPE,stderr=subprocess.DEVNULL)
    import threading
    def feed():
        try: p.stdin.write(data); p.stdin.close()
        except BrokenPipeError: pass
    threading.Thread(target=feed,daemon=True).start(); return p
print('nothing           %.0f dB'%level(rec(1)))
p=play(tone(13)); time.sleep(.4)
print('tone              %.0f dB'%level(rec(1.2)))
for newer,name in ((True,'newer'),(False,'older')):
    os.write(fd,report(0x60,0x60,newer)); time.sleep(.2)
    print('tone+rumble %s %.0f dB'%(name,level(rec(1.2))))
    os.write(fd,report(0,0)); time.sleep(.3)
    print('tone after stop   %.0f dB'%level(rec(1.2)))
p.terminate(); p.wait(); time.sleep(.3)
os.write(fd,report(0x60,0x60)); time.sleep(.2)
print('rumble alone      %.0f dB'%level(rec(1)))
os.write(fd,report(0,0)); time.sleep(.3)
print('nothing           %.0f dB'%level(rec(1)))
p=play(tone(2.2)); time.sleep(.4); print('tone, begun after a rumble %.0f dB'%level(rec(1.2))); p.terminate()
os.write(fd,report(0,0))
