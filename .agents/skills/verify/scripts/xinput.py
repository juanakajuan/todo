#!/usr/bin/env python3
"""Send real X11 input (XTEST) to the nested Xwayland that runs the todo app.

Usage (DISPLAY and XAUTHORITY must point at the nested Xwayland; verify.sh sets them):
  xinput.py key ctrl+n            one chord; names: ctrl shift alt super enter esc tab
                                  backspace delete up down left right space, or any X keysym
  xinput.py type "buy milk"       type text one character at a time
  xinput.py click X Y [N]         left-click N times (default 1) at screen pixel X,Y
  xinput.py windows               list mapped top-level windows as "id WxH+X+Y"
"""

import ctypes
import sys
import time
from ctypes import POINTER, Structure, byref, c_char_p, c_int, c_uint, c_ulong, c_void_p

x11 = ctypes.cdll.LoadLibrary("libX11.so.6")
xtst = ctypes.cdll.LoadLibrary("libXtst.so.6")

x11.XOpenDisplay.restype = c_void_p
x11.XOpenDisplay.argtypes = [c_char_p]
x11.XDefaultRootWindow.restype = c_ulong
x11.XDefaultRootWindow.argtypes = [c_void_p]
x11.XStringToKeysym.restype = c_ulong
x11.XStringToKeysym.argtypes = [c_char_p]
x11.XKeysymToKeycode.restype = ctypes.c_ubyte
x11.XKeysymToKeycode.argtypes = [c_void_p, c_ulong]
x11.XKeycodeToKeysym.restype = c_ulong
x11.XKeycodeToKeysym.argtypes = [c_void_p, ctypes.c_ubyte, c_int]
x11.XFlush.argtypes = [c_void_p]
x11.XSync.argtypes = [c_void_p, c_int]
x11.XQueryTree.argtypes = [c_void_p, c_ulong, POINTER(c_ulong), POINTER(c_ulong),
                           POINTER(POINTER(c_ulong)), POINTER(c_uint)]
xtst.XTestFakeKeyEvent.argtypes = [c_void_p, c_uint, c_int, c_ulong]
xtst.XTestFakeButtonEvent.argtypes = [c_void_p, c_uint, c_int, c_ulong]
xtst.XTestFakeMotionEvent.argtypes = [c_void_p, c_int, c_int, c_int, c_ulong]


class XWindowAttributes(Structure):
    _fields_ = [("x", c_int), ("y", c_int), ("width", c_int), ("height", c_int),
                ("border_width", c_int), ("depth", c_int), ("visual", c_void_p),
                ("root", c_ulong), ("class_", c_int), ("bit_gravity", c_int),
                ("win_gravity", c_int), ("backing_store", c_int),
                ("backing_planes", c_ulong), ("backing_pixel", c_ulong),
                ("save_under", c_int), ("colormap", c_ulong), ("map_installed", c_int),
                ("map_state", c_int), ("all_event_masks", ctypes.c_long),
                ("your_event_mask", ctypes.c_long), ("do_not_propagate_mask", ctypes.c_long),
                ("override_redirect", c_int), ("screen", c_void_p)]


x11.XGetWindowAttributes.argtypes = [c_void_p, c_ulong, POINTER(XWindowAttributes)]

NAMES = {
    "ctrl": "Control_L", "shift": "Shift_L", "alt": "Alt_L", "super": "Super_L",
    "enter": "Return", "esc": "Escape", "tab": "Tab", "backspace": "BackSpace",
    "delete": "Delete", "up": "Up", "down": "Down", "left": "Left", "right": "Right",
    "space": "space",
}
CHARS = {
    " ": "space", "-": "minus", "+": "plus", "/": "slash", ":": "colon", ".": "period",
    ",": "comma", "_": "underscore", "'": "apostrophe", "!": "exclam", "?": "question",
    "#": "numbersign", "@": "at",
}
STEP = 0.02

display = x11.XOpenDisplay(None)
if not display:
    sys.exit("cannot open X display: run through verify.sh, which sets DISPLAY")


def keycode(keysym_name):
    sym = x11.XStringToKeysym(keysym_name.encode())
    code = x11.XKeysymToKeycode(display, sym) if sym else 0
    if not code:
        sys.exit(f"no keycode for {keysym_name!r}")
    return sym, code


def press(code, down):
    xtst.XTestFakeKeyEvent(display, code, int(down), 0)
    x11.XFlush(display)
    time.sleep(STEP)


def chord(spec):
    names = [NAMES.get(p, p) for p in spec.split("+")]
    codes = [keycode(n)[1] for n in names]
    for c in codes:
        press(c, True)
    for c in reversed(codes):
        press(c, False)


def type_text(text):
    _, shift = keycode("Shift_L")
    for ch in text:
        sym, code = keycode(CHARS.get(ch, ch))
        shifted = x11.XKeycodeToKeysym(display, code, 0) != sym
        if shifted:
            press(shift, True)
        press(code, True)
        press(code, False)
        if shifted:
            press(shift, False)


def click(x, y, count, button=1):
    xtst.XTestFakeMotionEvent(display, -1, x, y, 0)
    x11.XFlush(display)
    time.sleep(0.1)
    for _ in range(count):
        xtst.XTestFakeButtonEvent(display, button, 1, 0)
        xtst.XTestFakeButtonEvent(display, button, 0, 0)
        x11.XFlush(display)
        time.sleep(0.05)


def windows():
    root = x11.XDefaultRootWindow(display)
    r, p, n = c_ulong(), c_ulong(), c_uint()
    kids = POINTER(c_ulong)()
    x11.XQueryTree(display, root, byref(r), byref(p), byref(kids), byref(n))
    for i in range(n.value):
        a = XWindowAttributes()
        x11.XGetWindowAttributes(display, kids[i], byref(a))
        if a.map_state == 2 and not a.override_redirect and a.width > 1:
            print(f"{kids[i]:#x} {a.width}x{a.height}+{a.x}+{a.y}")


def main(argv):
    match argv:
        case ["key", spec]:
            chord(spec)
        case ["type", text]:
            type_text(text)
        case ["click", x, y]:
            click(int(x), int(y), 1, 1)
        case ["click", x, y, n]:
            click(int(x), int(y), int(n), 1)
        case ["rclick", x, y]:
            click(int(x), int(y), 1, 3)
        case ["windows"]:
            windows()
        case _:
            sys.exit(__doc__)
    x11.XSync(display, 0)


main(sys.argv[1:])
