import os
src=open(os.path.join(os.path.dirname(os.path.abspath(__file__)),'hap.py')).read().split("print('nothing")[0]
exec(src)
import fcntl,ctypes
ev=None
for e in glob.glob('/sys/class/input/event*'):
    if open(e+'/device/name').read().strip().endswith('DualSense Wireless Controller') and '/usb' in os.path.realpath(e): ev='/dev/input/'+os.path.basename(e)
ef=os.open(ev,os.O_RDWR)
def ff(strong,weak,ms):
    # struct ff_effect: type,id,direction,trigger(2),replay(2),pad,union
    b=bytearray(48); struct.pack_into('<HhHHHHH',b,0,0x50,-1,0,0,0,ms,0); struct.pack_into('<HH',b,16,strong,weak)
    r=fcntl.ioctl(ef,0x40304580,bytes(b)) if False else None
    buf=(ctypes.c_char*48).from_buffer(b); fcntl.ioctl(ef,0x40304580,buf); return struct.unpack_from('<h',b,2)[0]
def go(i,v): os.write(ef,struct.pack('<qqHHi',0,0,0x15,i,v))
def say(w): print('%-34s %.0f dB'%(w,level(rec(1.1))),flush=True)
p=play(tone(17)); time.sleep(.4)
say('tone')
i=ff(0x6000,0x6000,5000)
go(i,1); time.sleep(.2); say('tone + kernel rumble'); go(i,0); time.sleep(.3); say('tone after kernel stop'); time.sleep(1); say('  a second later')
os.write(fd,report(0,0)); time.sleep(.3); say('after a report marking nothing')
r=bytearray(report(0,0)); r[1]=0x02; os.write(fd,bytes(r)); time.sleep(.3); say('haptics select alone (0x02)')
os.write(fd,report(0,0)); time.sleep(.3); say('after a report marking nothing')
r=bytearray(report(0x60,0x60)); r[1]=0; os.write(fd,bytes(r)); time.sleep(.3); say('vibration v2 without select'); os.write(fd,report(0,0)); time.sleep(.2); say('after a report marking nothing')
p.terminate(); fcntl.ioctl(ef,0x40044581,i)
