# For x11.sh and wayland.sh: a home folder of its own, a microphone made of nothing, and checks.
set -u
APP=$(realpath "$1"); mkdir -p "$2"; OUT=$(realpath "$2"); HERE=$(realpath "$(dirname "$0")")
export HOME="$OUT/home" LANG=C.UTF-8 XDG_RUNTIME_DIR="$OUT/run" GTK_A11Y=none NO_AT_BRIDGE=1
unset XDG_CONFIG_HOME XDG_DATA_HOME XDG_CACHE_HOME
mkdir -p "$HOME" "$XDG_RUNTIME_DIR"; chmod 700 "$XDG_RUNTIME_DIR"
CONF="$HOME/.config/avatype/config.txt"; FAILED=0
ok() { echo "ok    $1"; }
bad() { echo "FAIL  $1"; FAILED=1; }
# is "what" "got" "wanted"
is() { if [ "$2" == "$3" ]; then ok "$1"; else bad "$1"; printf '  got:    %q\n  wanted: %q\n' "$2" "$3"; fi; }
# has "what" "got" words...
has() { local n=$1 g; g=$(echo "$2" | tr 'A-Z' 'a-z'); shift 2; for w in "$@"; do [[ "$g" == *"$w"* ]] || { bad "$n: no \"$w\" in: $g"; return; }; done; ok "$n: $g"; }
# until_ seconds command...
until_() { local n=$(($1 * 10)); shift; for ((i = 0; i < n; i++)); do "$@" >/dev/null 2>&1 && return 0; sleep 0.1; done; return 1; }
conf() { mkdir -p "$(dirname "$CONF")"; printf '%s\n' lang=en hotkey=0 x=600 y=500 ui=en update=0 commands=1 fix=1 "$@" > "$CONF"; }
listening() { [ -S "$XDG_RUNTIME_DIR/avatype.sock" ]; }
run() { "$APP" --debug "$@" >> "$OUT/avatype.log" 2>&1 & until_ 15 listening || bad "the program did not start"; sleep 2; }
stop() { "$APP" --quit; until_ 10 not_listening || bad "the program did not end"; sleep 0.3; }
not_listening() { ! listening; }
sound() {
    pulseaudio --daemonize=yes --exit-idle-time=-1 -n -L module-native-protocol-unix -L "module-null-sink sink_name=air" \
        -L "module-remap-source master=air.monitor source_name=mic source_properties=device.description=TestMic" 2>> "$OUT/pulse.log"
    pactl set-default-sink air; pactl set-default-source mic
    pico2wave -l en-US -w "$OUT/pico.wav" "The weather is very nice today, and we are going to walk to the park with our friends."
    ffmpeg -v error -y -i "$OUT/pico.wav" -ar 16000 -ac 1 "$OUT/en.wav"
}
