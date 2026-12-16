# The tone on a real DualSense's actuators, around a rumble the driver plays.
import os,struct,time,fcntl,glob,subprocess,array,math,sys
R=48000; what=sys.argv[1]
def find(pat,end):
    for p in glob.glob(pat):
        if open(p).read().strip().endswith(end): return p.split('/')[4]
for _ in range(100):
    ev=find('/sys/class/input/event*/device/name','DualSense Wireless Controller'); card=[l for l in open('/proc/asound/cards') if 'DualSense' in l]
    if ev and card: break
    time.sleep(.1)
hw='hw:%d,0'%int(card[0].split()[0]); time.sleep(1.5)
raw=[ '/dev/'+os.path.basename(h) for h in glob.glob('/sys/class/hidraw/hidraw*') if '0CE6' in open(h+'/device/uevent').read()][0]
f=os.open('/dev/input/'+ev,os.O_RDWR); hid=os.open(raw,os.O_RDWR)
nothing=bytes([2])+bytes(47); os.write(hid,nothing)
a=array.array('h')
for i in range(R*30): v=int(16383*math.sin(2*math.pi*250*i/R)); a.extend((0,0,v,v))
open('/tmp/tone.raw','wb').write(a.tobytes())
def level():
    d=subprocess.run(['arecord','-q','-D',hw,'-f','S16_LE','-r',str(R),'-c','2','-t','raw','-s',str(R)],capture_output=True).stdout
    x=array.array('h'); x.frombytes(d[:len(d)//4*4]); x=x[0::2][R//5:]; w=R//10; b=[]
    for s in range(0,len(x)-w+1,w):
        c=sum(x[s+i]*math.cos(2*math.pi*250*i/R) for i in range(w)); q=sum(x[s+i]*math.sin(2*math.pi*250*i/R) for i in range(w)); b.append(2*math.hypot(c,q)/w/32768)
    b.sort(); m=b[len(b)//2] if b else 0; return 20*math.log10(m) if m>0 else -999
def say(n): print('REAL %-8s %-34s %.0f dB'%(what,n,level()),flush=True)
def ff(s,w):
    b=bytearray(48); struct.pack_into('<HhHHHHH',b,0,0x50,-1,0,0,0,20000,0); struct.pack_into('<HH',b,16,s,w); fcntl.ioctl(f,0x40304580,b); return struct.unpack_from('<h',b,2)[0]
def go(i,v): os.write(f,struct.pack('<qqHHi',0,0,0x15,i,v)); time.sleep(.4)
say('nothing')
p=subprocess.Popen(['aplay','-q','-D',hw,'-f','S16_LE','-r',str(R),'-c','4','-t','raw','/tmp/tone.raw']); time.sleep(.6)
say('tone, no rumble yet'); i=ff(0x6000,0x6000)
for n in ('first','second'):
    go(i,1); say('tone, during the %s rumble'%n); go(i,0); say('tone, after the %s rumble'%n)
os.write(hid,nothing); time.sleep(.3); say('tone, after an empty report')
p.terminate(); p.wait(); time.sleep(.4); go(i,1); say('rumble alone'); go(i,0); time.sleep(.3); say('rumble ended, no tone')
