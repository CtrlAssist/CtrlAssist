# A USB DualSense made through uhid that answers what hid-playstation asks as
# it binds, then logs every output report while a rumble is played and stopped.
import os,struct,time,sys,threading,fcntl,glob
fd=os.open('/dev/uhid',os.O_RDWR); desc=bytes.fromhex(open(sys.argv[1]).read())
b=struct.pack('<I128s64s64sHHIIII4096s',11,b'Fake DualSense',b'fake/input0',b'02:00:00:00:00:01',len(desc),3,0x054c,0x0ce6,0x8111,0,desc); os.write(fd,b.ljust(4380,b'\0'))
def feature(n):
    if n==5: d=bytearray(41); struct.pack_into('<hhhhhhhhhhhhhhhhh',d,1,0,0,0,8839,-8839,8839,-8839,8839,-8839,540,540,8192,-8192,8192,-8192,8192,-8192); d[0]=5
    elif n==9: d=bytearray(20); d[0]=9; d[1:7]=bytes([1,0,0,0,0,2])
    elif n==0x20: d=bytearray(64); d[0]=0x20; d[44:46]=struct.pack('<H',int(sys.argv[2],16))
    else: d=bytearray(1)
    return bytes(d)
out=[]
def pump():
    while True:
        e=os.read(fd,4380); t=struct.unpack_from('<I',e)[0]
        if t==9:
            i,n,k=struct.unpack_from('<IBB',e,4); d=feature(n); os.write(fd,struct.pack('<IIHH4096s',10,i,0,len(d),d).ljust(4380,b'\0'))
        elif t==13: os.write(fd,struct.pack('<IIH',14,struct.unpack_from('<I',e,4)[0],0).ljust(4380,b'\0'))
        elif t==6: size=struct.unpack_from('<H',e,4+4096)[0]; out.append(e[4:4+size])
threading.Thread(target=pump,daemon=True).start()
ev=None
for _ in range(100):
    for p in glob.glob('/sys/class/input/event*/device/name'):
        if open(p).read().strip()=='Fake DualSense' or open(p).read().strip().endswith('DualSense Wireless Controller'): ev='/dev/input/'+p.split('/')[4]
    if ev: break
    time.sleep(.1)
print('node',ev); time.sleep(1); f=os.open(ev,os.O_RDWR)
def play(strong,weak):
    b=bytearray(48); struct.pack_into('<HhHHHHH',b,0,0x50,-1,0,0,0,5000,0); struct.pack_into('<HH',b,16,strong,weak); fcntl.ioctl(f,0x40304580,b); return struct.unpack_from('<h',b,2)[0]
def show(w):
    time.sleep(.4)
    for r in out: print('%-22s flag0=%02x flag2=%02x right=%02x left=%02x'%(w,r[1],r[39],r[3],r[4]))
    if not out: print('%-22s no report'%w)
    out.clear()
out.clear(); i=play(0x6000,0x4000)
os.write(f,struct.pack('<qqHHi',0,0,0x15,i,1)); show('rumble')
os.write(f,struct.pack('<qqHHi',0,0,0x15,i,0)); show('stop')
j=play(0,0x4000); os.write(f,struct.pack('<qqHHi',0,0,0x15,j,1)); show('weak motor alone')
os.write(f,struct.pack('<qqHHi',0,0,0x15,j,0)); show('stop')
