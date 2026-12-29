#!/bin/bash
# Uses the program on Wayland: on Sway, and with a stand-in for the portal of GNOME and KDE: wayland.sh program folder
source "$(dirname "$0")/common.sh"
exec > >(tee "$OUT/results.txt") 2>&1
unset DISPLAY; export WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_RENDERER=pixman XDG_SESSION_TYPE=wayland
printf 'xwayland force\noutput HEADLESS-1 resolution 1280x900\nexec env > "%s/sway.env"\n' "$OUT" > "$OUT/sway.conf"
sway -c "$OUT/sway.conf" > "$OUT/sway.log" 2>&1 & until_ 15 grep -q ^DISPLAY= "$OUT/sway.env"
export $(grep -E '^(DISPLAY|WAYLAND_DISPLAY|SWAYSOCK)=' "$OUT/sway.env")
sound
field() { rm -f "$OUT/field.txt"; GDK_BACKEND=wayland python3 "$HERE/field.py" "$OUT/field.txt" & FIELD=$!; until_ 10 bash -c "swaymsg -t get_tree | grep -q '\"field\"'"; swaymsg '[title="^field$"]' focus > /dev/null; sleep 0.7; }
typed() { cat "$OUT/field.txt" 2> /dev/null; }
close() { kill $FIELD; wait $FIELD 2> /dev/null; sleep 0.3; }
TEXT=$'سلام، می‌خواهم «کتاب‌ها» را بخوانم؟\n--Hello, World! ۲۵'

export XDG_CURRENT_DESKTOP=sway
field; "$APP" --type "$TEXT"; sleep 1; is "types with wtype" "$(typed)" "$TEXT"; close
conf; run; field
"$APP" --toggle; sleep 0.4; paplay "$OUT/en.wav"; "$APP" --toggle; until_ 40 test -s "$OUT/field.txt"; sleep 1.5
has "dictation with --toggle" "$(typed)" weather today park friends; close; stop

# GNOME and KDE: through the portal
export XDG_CURRENT_DESKTOP=GNOME
python3 "$HERE/portal.py" "$OUT/portal.log" 2> "$OUT/portal.err" & PORTAL=$!; sleep 1
conf; run; sleep 1.5
has "asks for the keyboard and the shortcut" "$(cat "$OUT/portal.log")" "remote session" "devices 1 persist 2 token -" "start" "shortcut toggle ctrl+shift+space"
is "keeps the permission" "$(cat "$HOME/.config/avatype/portal.txt")" secret-1
kill -USR1 $PORTAL; sleep 0.5; paplay "$OUT/en.wav"; kill -USR1 $PORTAL; until_ 40 grep -q "key 42 0" "$OUT/portal.log"; sleep 0.3
is "presses Shift+Insert" "$(grep key "$OUT/portal.log" | tr '\n' ' ')" "key 42 1 key 110 1 key 110 0 key 42 0 "
has "with the text on the clipboard" "$(wl-paste -n)" weather today park friends
stop; run; sleep 1.5; has "gives the permission back the next time" "$(cat "$OUT/portal.log")" "token secret-1"; stop
kill $PORTAL; sleep 0.5; conf; run
"$APP" --toggle; sleep 0.4; paplay "$OUT/en.wav"; "$APP" --toggle; sleep 6
has "without a portal the text is left on the clipboard" "$(wl-paste -n)" weather park; stop

echo "--- log"; tail -30 "$OUT/avatype.log"; cat "$OUT/portal.err"; pulseaudio --kill; swaymsg exit
exit $FAILED
