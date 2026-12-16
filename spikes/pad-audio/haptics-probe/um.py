import subprocess,array,math,sys,time,wave,threading
R=48000
def mk(ch,fs,amp=.25,sec=2.5):
    a=array.array('h')
    for i in range(int(sec*R)): a.extend(int(32767*amp*math.sin(2*math.pi*f*i/R)) if f else 0 for f in fs)
    w=wave.open('t.wav','wb'); w.setnchannels(ch); w.setsampwidth(2); w.setframerate(R); w.writeframes(a.tobytes()); w.close()
def run(name,cmd):
    p=subprocess.Popen(cmd,stdout=subprocess.DEVNULL,stderr=subprocess.PIPE); time.sleep(.6)
    r=subprocess.Popen(['pw-record','--target','upmix-test','-P','{ stream.capture.sink=true }','--rate','48000','--channels','4','--channel-map','FL,FR,RL,RR','--format','f32','--raw','-'],stdout=subprocess.PIPE,stderr=subprocess.DEVNULL)
    d=b''
    while len(d)<R*16: d+=r.stdout.read(4096)
    r.terminate(); p.terminate()
    x=array.array('f'); x.frombytes(d[:len(d)//16*16]); x=x[R:]
    o=[]
    for c in range(4):
        y=x[c::4]; m=math.sqrt(sum(v*v for v in y)/len(y)); o.append('%6.1f'%(20*math.log10(m)) if m>1e-6 else '  none')
    print('%-38s FL %s FR %s RL %s RR %s'%(name,*o),flush=True)
for what,ch,fs in (('stereo, same both sides',2,(440,440)),('stereo, a tone each side',2,(440,554)),('stereo, 60 Hz both',2,(60,60)),('mono',1,(440,)),('four channels, front only',4,(440,440,0,0)),('four channels, rear only',4,(0,0,250,250))):
    mk(ch,fs)
    run('PipeWire: '+what,['pw-play','--target','upmix-test','t.wav'])
    if len(sys.argv)>1: run('PulseAudio: '+what,[sys.argv[1],'--device=upmix-test','t.wav'])
