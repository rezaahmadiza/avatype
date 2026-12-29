#!/bin/bash
# Uses the program on an X11 desktop: x11.sh program folder-for-results [part]
# Parts: typing dictation options files windows install; all without a name
PART=${3:-}
source "$(dirname "$0")/common.sh"
exec > >(tee "$OUT/results.txt") 2>&1
part() { [ -z "$PART" ] || [ "$PART" == "$1" ]; }
unset WAYLAND_DISPLAY; export XDG_SESSION_TYPE=x11
Xvfb :9 -screen 0 1280x900x24 > /dev/null 2>&1 & export DISPLAY=:9
until_ 10 xdotool getmouselocation
openbox > "$OUT/openbox.log" 2>&1 & picom --backend xrender --config /dev/null > /dev/null 2>&1 &
until_ 10 xdotool get_desktop || echo "no window manager" # answers once openbox is ready
sound
shot() { import -window root "$OUT/$1.png"; }
# in front and with the keyboard: the window manager calls a window active long before that
front() { xdotool search --onlyvisible --name "$1" windowactivate; sleep 0.2; [[ "$(xdotool getwindowfocus getwindowname)" =~ $1 ]]; }
focus() { until_ 10 front "$1" || { bad "no window $1"; echo "  keyboard: $(xdotool getwindowfocus 2>&1) $(xdotool getwindowfocus getwindowname 2>&1), active: $(xdotool getactivewindow getwindowname 2>&1), there: $(xdotool search --onlyvisible --name "$1" 2>&1 | xargs)"; shot no-window; }; sleep 0.2; }
picture() { local w; w=$(xdotool search --onlyvisible --name "$1" | tail -1); [ -n "$w" ] && import -window "$w" "$OUT/$2.png" || bad "no window $1"; }
key() { xdotool key --clearmodifiers "$1"; }
field() { rm -f "$OUT/field.txt"; python3 "$HERE/field.py" "$OUT/field.txt" ${1:-} & FIELD=$!; focus '^field$'; }
# the heights of the program's windows, the tallest last
heights() { for w in $(xdotool search --onlyvisible --class avatype); do xdotool getwindowgeometry --shell "$w" | sed -n 's/^HEIGHT=//p'; done | sort -n | xargs; }
typed() { cat "$OUT/field.txt" 2> /dev/null; }
close() { kill $FIELD; wait $FIELD 2> /dev/null; }

if part files; then
# --- without a window
"$APP" --transcribe "$OUT/en.wav" en "$OUT/t.txt" && has "recognizes English" "$(head -1 "$OUT/t.txt")" weather today park friends
ffmpeg -v error -y -i "$OUT/en.wav" "$OUT/talk.mp3" && "$APP" --transcribe "$OUT/talk.mp3" en "$OUT/t.txt" && has "reads mp3 with ffmpeg" "$(head -1 "$OUT/t.txt")" weather park
mkdir -p "$OUT/no-ffmpeg"; ffmpeg -v error -y -i "$OUT/en.wav" "$OUT/talk.ogg"
PATH="$OUT/no-ffmpeg" "$APP" --transcribe "$OUT/talk.ogg" en "$OUT/t.txt" && has "reads ogg with GStreamer" "$(head -1 "$OUT/t.txt")" weather park
espeak-ng -v fa -s 130 -w "$OUT/fa-raw.wav" "سلام. امروز هوا خیلی خوب است و ما به پارک می‌رویم." && ffmpeg -v error -y -i "$OUT/fa-raw.wav" -ar 16000 -ac 1 "$OUT/fa.wav"
"$APP" --transcribe "$OUT/fa.wav" fa "$OUT/fa.txt"; echo "      Persian (a robot's voice, to compare with Windows): $(head -1 "$OUT/fa.txt")"

# --- a file dropped on the button
conf srt=1; run; mkdir -p "$OUT/drop"; cp "$OUT/talk.mp3" "$OUT/drop/"
python3 "$HERE/drag.py" "$OUT/drop/talk.mp3" & D=$!; until_ 10 xdotool search --name '^drag$'; sleep 0.7
xdotool mousemove 80 570 mousedown 1; for x in 120 200 300 400 500 580 620 632; do xdotool mousemove $x 540; sleep 0.08; done; sleep 0.4; xdotool mouseup 1
until_ 40 test -s "$OUT/drop/talk.srt"; kill $D
has "a dropped file becomes text" "$(cat "$OUT/drop/talk.txt" 2> /dev/null)" weather park
has "and subtitles" "$(cat "$OUT/drop/talk.srt" 2> /dev/null)" "00:00:0" "-->" weather; stop
fi

if part typing; then
# --- typing, on several keyboards
TEXT=$'سلام، می‌خواهم «کتاب‌ها» را در ۲۵ تیر بخوانم؛ خوب است؟\nHello, World! It costs $5 & 10% (OK) - پژگچ ئأؤإ'
for round in 1 2 3; do # an error of timing does not show every time
for layout in us ir us,ir de; do
    setxkbmap "$layout"; field
    "$APP" --type "$TEXT"; sleep 0.7
    is "types on the keyboard $layout" "$(typed)" "$TEXT"; close
done
for layout in us ir de; do
    setxkbmap "$layout"; field 0.012 # a busy program, far behind with its keys
    "$APP" --type "$TEXT"; sleep 0.7
    is "types into a slow program on the keyboard $layout" "$(typed)" "$TEXT"; close
done
done
setxkbmap us; field; key Caps_Lock; "$APP" --type "Hello abc"; sleep 0.5; is "types with Caps Lock on" "$(typed)" "Hello abc"; key Caps_Lock; close
xterm -u8 -T term -e "cat > '$OUT/xterm.txt'" & focus '^term$'; sleep 0.5
"$APP" --type $'سلام abc'; sleep 0.5; key Return; sleep 0.2; key ctrl+d; sleep 0.5; is "types in a terminal" "$(cat "$OUT/xterm.txt")" "سلام abc"
fi

if part dictation; then
# --- dictation
conf; run; shot button
field; focus '^field$'
key ctrl+shift+space; sleep 0.4; shot recording; paplay "$OUT/en.wav"; sleep 0.3; key ctrl+shift+space; sleep 0.2; shot processing
until_ 40 test -s "$OUT/field.txt"; sleep 2
has "dictation by shortcut" "$(typed)" weather today park friends; close
field; xdotool mousemove 632 532 click 1; sleep 0.4; paplay "$OUT/en.wav"; sleep 0.3; xdotool click 1
until_ 40 test -s "$OUT/field.txt"; sleep 2
has "dictation by click, the focus stays in the field" "$(typed)" weather today park friends; close
xdotool mousemove 632 532 mousedown 1 mousemove 700 600 mousemove 832 632 mouseup 1; sleep 0.5
is "the button can be dragged" "$(grep -E '^[xy]=' "$CONF" | tr '\n' ' ')" "x=800 y=600 "
xdotool mousemove 832 632 click 3; sleep 0.8; shot menu; key Escape; sleep 0.3
stop
fi

if part options; then
# --- ended and started again at once, as after an update: the shortcut must be free
conf; : > "$OUT/again.log"
for i in 1 2 3 4 5 6; do
    "$APP" >> "$OUT/again.log" 2>&1 & until_ 15 listening || bad "start $i"; sleep 0.$i; "$APP" --quit; until_ 10 not_listening || bad "end $i"
done
is "the shortcut is free when the program starts again" "$(grep -c "Another program" "$OUT/again.log")" 0; sleep 1

# --- realtime
conf live=1; run; field
key ctrl+shift+space; sleep 0.4; (paplay "$OUT/en.wav"; paplay "$OUT/en.wav"; touch "$OUT/spoken") & W=$!
until_ 12 test -s "$OUT/field.txt"; shot realtime; early=$(typed); tall=$(heights); [ -e "$OUT/spoken" ] && early=; wait $W; sleep 0.5; key ctrl+shift+space; sleep 5
has "realtime dictation" "$(typed)" weather today park friends
[ -n "$early" ] && ok "words came while speaking: $early" || bad "no words while speaking"
[[ "$tall" == *" "* && ${tall##* } -lt 100 ]] && ok "the text panel is small: $tall" || bad "the button and a small text panel: $tall"; close; stop

# --- the other microphone setting, and a hidden button
conf mic=TestMic hidden=1; run; field
key ctrl+shift+space; sleep 0.4; shot hidden-recording; paplay "$OUT/en.wav"; key ctrl+shift+space; until_ 40 test -s "$OUT/field.txt"; sleep 2
has "a chosen microphone" "$(typed)" weather park; close; stop

# --- a taken shortcut is reported
conf hotkey=3; python3 - <<'PY' & T=$!
import ctypes, time
x = ctypes.CDLL("libX11.so.6"); x.XOpenDisplay.restype = ctypes.c_void_p; x.XDefaultRootWindow.argtypes = [ctypes.c_void_p]; x.XDefaultRootWindow.restype = ctypes.c_ulong
d = x.XOpenDisplay(None); x.XGrabKey(ctypes.c_void_p(d), 74, 0, ctypes.c_ulong(x.XDefaultRootWindow(d)), 0, 1, 1); x.XSync(ctypes.c_void_p(d), 0); time.sleep(60)
PY
sleep 1; run; sleep 1; shot taken; grep -q "Another program uses F8" "$OUT/avatype.log" && ok "a taken shortcut is reported" || bad "a taken shortcut"; key Return; kill $T; stop
fi

if part windows; then
# --- the settings window
conf; run; "$APP"; sleep 1; for p in 0 1 2 3 4; do "$APP" --page $p; sleep 0.7; picture 'AvaType - Settings' en-$p; done
# the switch on page 1: by keyboard
"$APP" --page 1; sleep 0.6; focus 'AvaType - Settings'
before=$(grep live= "$CONF")
for i in $(seq 1 14); do key Tab; sleep 0.1; done; shot focus
for i in $(seq 1 14); do key shift+Tab; done
# the seven buttons at the side, then the microphone, then the first switch
for n in 7 8 9 10; do
    "$APP" --page 1; sleep 0.4; focus 'AvaType - Settings'; for ((j = 0; j < n; j++)); do key Tab; done; key space; sleep 0.4
    [ "$(grep live= "$CONF")" != "$before" ] && break; key Escape; sleep 0.2; "$APP"; sleep 0.4
done
[ "$(grep live= "$CONF")" != "$before" ] && ok "a switch works by keyboard" || bad "a switch by keyboard"
shot settings; stop
conf ui=fa lang=fa; mkdir -p "$HOME/.config/gtk-3.0"; run; "$APP"; sleep 1
for p in 0 1 2 4; do "$APP" --page $p; sleep 0.7; picture 'تنظیمات' fa-$p; done
key Escape; xdotool mousemove 632 532 click 3; sleep 0.8; shot fa-menu; key Escape; stop
printf '[Settings]\ngtk-application-prefer-dark-theme=1\n' > "$HOME/.config/gtk-3.0/settings.ini"; conf ui=fa; run; "$APP"; sleep 1.2; shot fa-dark; stop; rm "$HOME/.config/gtk-3.0/settings.ini"
fi

if part install; then
# --- installing, and an update from a release that a false curl serves
conf update=1; "$APP" --install; until_ 15 listening; sleep 1
is "installed" "$("$HOME/.local/bin/avatype" --version)" "$("$APP" --version)"
command -v desktop-file-validate > /dev/null && desktop-file-validate "$HOME"/.local/share/applications/*.desktop
[ -s "$HOME/.local/share/icons/hicolor/256x256/apps/io.github.rezaahmadiza.AvaType.png" ] && ok "has an icon" || bad "icon"
"$HOME/.local/bin/avatype" --quit; until_ 10 not_listening
mkdir -p "$OUT/shim" "$OUT/release"; cp "$APP" "$OUT/release/AvaType-Linux-x86_64"; printf 'x' >> "$OUT/release/AvaType-Linux-x86_64"
sum=$(sha256sum "$OUT/release/AvaType-Linux-x86_64" | cut -d' ' -f1); printf 'version=9.9.9\nsha256=%064d\nlinux=%s\n' 0 "$sum" > "$OUT/release/latest.txt"
cat > "$OUT/shim/curl" <<SH
#!/bin/bash
f="$OUT/release/\$(basename "\${@: -1}")"
printf 'HTTP/2 302 \r\nlocation: https://x\r\ncontent-length: 0\r\n\r\nHTTP/2 200 \r\ncontent-length: %s\r\n\r\n' \$(stat -c %s "\$f"); cat "\$f"
SH
chmod +x "$OUT/shim/curl"; PATH="$OUT/shim:$PATH" "$HOME/.local/bin/avatype" >> "$OUT/avatype.log" 2>&1 & until_ 15 listening; sleep 23
P=$(pgrep -f "^$HOME/.local/bin/avatype" | head -1)
xdotool mousemove 632 532 click 3; sleep 0.8; shot update-menu; key Up; sleep 0.2; key Up; sleep 0.2; key Return; sleep 1.2; shot update-question; is "the question has the keyboard" "$(xdotool getactivewindow getwindowname)" Update; key Return
until_ 30 bash -c "[ \"\$(sha256sum '$HOME/.local/bin/avatype' | cut -d' ' -f1)\" == $sum ]" && ok "the update is installed" || bad "the update is not installed"
until_ 20 bash -c "! kill -0 $P" ; until_ 15 listening && ok "the new version runs" || bad "the new version does not run"
is "settings are kept" "$(grep -c '^x=600' "$CONF")" 1
"$HOME/.local/bin/avatype" --uninstall; [ ! -e "$HOME/.local/bin/avatype" ] && [ -s "$CONF" ] && not_listening && ok "uninstalled" || bad "uninstall"
fi

pgrep openbox > /dev/null || echo "openbox has ended: $(tail -3 "$OUT/openbox.log")"
echo "--- log"; tail -40 "$OUT/avatype.log"; rm -rf "$OUT/release" "$HOME/.cache"; pulseaudio --kill
exit $FAILED
