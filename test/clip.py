import sys, time
from Xlib import X, display
from Xlib.protocol import event

text = sys.argv[1] if len(sys.argv) > 1 else "hello"
d = display.Display()
w = d.screen().root.create_window(0, 0, 10, 10, 0, d.screen().root_depth,
                                  X.InputOutput, X.CopyFromParent)
CLIPBOARD = d.intern_atom("CLIPBOARD")
UTF8 = d.intern_atom("UTF8_STRING")
TARGETS = d.intern_atom("TARGETS")
ATOM = d.intern_atom("ATOM")
TEXT = d.intern_atom("TEXT")
w.set_selection_owner(CLIPBOARD, X.CurrentTime)
d.flush()

deadline = time.time() + 300
while time.time() < deadline:
    while d.pending_events():
        e = d.next_event()
        if e.type == X.SelectionRequest:
            prop = (e.property if e.property != 0 else e.target)
            if e.target == TARGETS:
                w.change_property(prop, ATOM, 32, [UTF8, TEXT, ATOM])
            else:
                data = text.encode("utf-8")
                w.change_property(prop, e.target, 8, data)
            ev = event.SelectionNotify(time=e.time, requestor=e.requestor,
                                       selection=e.selection, target=e.target,
                                       property=prop)
            e.requestor.send_event(ev)
            d.flush()
    time.sleep(0.02)
