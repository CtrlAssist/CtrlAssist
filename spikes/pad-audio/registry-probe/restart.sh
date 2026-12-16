S=/tmp/claude-1000/s/704079067094/scratchpad; MODE=$1; R=$(mktemp -d $S/run.XXXX)
PW=/nix/store/qldfad58fzh5k560r4fql9x1iqcynzav-pipewire-1.6.11
WP=/nix/store/4b72l4kzg6ndda507gmxxadlzxcy4msx-wireplumber-0.5.20
export SPA_PLUGIN_DIR=$PW/lib/spa-0.2 PIPEWIRE_RUNTIME_DIR=$R XDG_RUNTIME_DIR=$R DBUS_SESSION_BUS_ADDRESS=unix:path=/nonexistent XDG_STATE_HOME=$R/state XDG_CONFIG_HOME=$R/config PIPEWIRE_MODULE_DIR=$PW/lib/pipewire-0.3
links() { $PW/bin/pw-link -l 2>&1 | grep -c '|->'; }
wp() { $WP/bin/wireplumber -p policy >>$R/wp.log 2>&1 & W=$!; }
if [ $MODE = held ]; then
  mkfifo $R/ctl; /nix/store/0mlpcw0dx9rrhwl43r9g977xqq2k9dcb-python3-3.13.12-env/bin/python3 -I $S/holder.py $R $PW <$R/ctl >>$R/srv.log 2>&1 & H=$!; exec 9>$R/ctl
  srv() { echo s >&9; }; down() { echo k >&9; }
else
  srv() { $PW/bin/pipewire >>$R/srv.log 2>&1 & SRV=$!; }; down() { kill -9 $SRV; }
fi
srv; sleep 1; wp; sleep 1
$S/target/debug/registry-probe stand-in > $R/probe.log 2>&1 & PR=$!
sleep 1; echo "first: links $(links)"
down; sleep 2; echo "down 2s: probe alive $(kill -0 $PR && echo yes), cpu $(ps -o time= -p $PR)"
kill $W 2>/dev/null; srv; sleep 1; echo "server back, no session manager: links $(links)"
wp; sleep 1.5; echo "session manager back: links $(links)"
kill $W; sleep .5; echo "session manager gone: links $(links)"
wp; sleep 1.5; echo "and back: links $(links)"
kill $PR; sleep .3; echo "probe gone: links $(links)"
kill $W; down; [ -n "$H" ] && { exec 9>&-; }; sleep .3
grep -v global $R/probe.log | cut -c1-200; echo "-- wp"; tail -3 $R/wp.log | cut -c1-200
