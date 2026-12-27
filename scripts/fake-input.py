#!/usr/bin/env python3
"""Uses the mouse and keyboard on the hidden desktop of the UI tests.

    scripts/fake-input.py STEP...

The pointer starts at 800,400, near the middle. Steps:
    -1, 1           turn the wheel up or down
    key:CODE        press a key, by its Linux key code
    ctrl:STEP       hold Ctrl during one of the above; shift: does the same
    move:X,Y        move the pointer by that much
    drag:X,Y        the same with the left button held; 0,0 is a click
    pause           wait for half a second
"""
import os
import sys
import time

from gi.repository import Gio, GLib

if os.environ.get("WAYLAND_DISPLAY") != "mXterm-test":
    sys.exit("Only for the hidden desktop: this would use your own mouse.")

NAME = "org.gnome.Mutter.RemoteDesktop"
LEFT_CTRL = 29
LEFT_BUTTON = 272
MODIFIERS = {"ctrl": LEFT_CTRL, "shift": 42}
bus = Gio.bus_get_sync(Gio.BusType.SESSION)


def call(path, interface, method, signature="()", *values):
    arguments = GLib.Variant(signature, values)
    return bus.call_sync(NAME, path, interface, method, arguments, None, 0, 5000, None)


session = call("/org/gnome/Mutter/RemoteDesktop", NAME, "CreateSession").unpack()[0]


def send(method, signature="()", *values):
    call(session, f"{NAME}.Session", method, signature, *values)
    time.sleep(0.05)


send("Start")
# Into the corner first, because only relative movements are possible.
send("NotifyPointerMotionRelative", "(dd)", -5000, -5000)
send("NotifyPointerMotionRelative", "(dd)", 800, 400)
# The first key press only makes the desktop add a keyboard; the window misses it.
if any("ctrl" in step or "key" in step for step in sys.argv):
    for is_down in (True, False):
        send("NotifyKeyboardKeycode", "(ub)", LEFT_CTRL, is_down)
time.sleep(0.3)
for step in sys.argv[1:]:
    if step == "pause":
        time.sleep(0.5)
        continue
    kind, _, value = step.rpartition(":")
    held = MODIFIERS.get(kind.partition(":")[0])
    if held:
        kind = kind.partition(":")[2]
        send("NotifyKeyboardKeycode", "(ub)", held, True)
    if kind == "key":
        send("NotifyKeyboardKeycode", "(ub)", int(value), True)
        send("NotifyKeyboardKeycode", "(ub)", int(value), False)
    elif kind in ("move", "drag"):
        x, y = map(float, value.split(","))
        if kind == "drag":
            send("NotifyPointerButton", "(ib)", LEFT_BUTTON, True)
        # A drag needs several movements to be recognised, a click none.
        count = 10 if kind == "drag" and (x or y) else 1
        for _ in range(count):
            send("NotifyPointerMotionRelative", "(dd)", x / count, y / count)
        if kind == "drag":
            send("NotifyPointerButton", "(ib)", LEFT_BUTTON, False)
    else:
        send("NotifyPointerAxisDiscrete", "(ui)", 0, int(value))
    if held:
        send("NotifyKeyboardKeycode", "(ub)", held, False)
send("Stop")
