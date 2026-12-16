src=open('/tmp/claude-1000/s/704079067094/scratchpad/um.py').read().split("for what,ch,fs")[0]; exec(src)
mk(2,(440,554))
for pr in ('channelmix.upmix=true','channelmix.upmix=true channelmix.upmix-method=simple','channelmix.upmix=true channelmix.upmix-method=none'):
    run(pr.replace('channelmix.',''),['pw-play','--target','upmix-test','-P','{ '+pr+' }','t.wav'])
