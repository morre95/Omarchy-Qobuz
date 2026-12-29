#!/usr/bin/python3
"""A virtual mouse for the test session, driven by lines on standard input.

    move <x> <y>             in pixels of a <width>x<height> layout
    click left|right|middle
    drag <x> <y>             press here, let go there
    scroll <steps>           down is positive

Speaks just enough of the Wayland wire protocol to use wlr-virtual-pointer, so
the tests need no extra package.
"""

import os
import socket
import struct
import sys
import time

BUTTONS = {"left": 0x110, "right": 0x111, "middle": 0x112}
DISPLAY, REGISTRY, SYNC, MANAGER, POINTER = 1, 2, 3, 4, 5
MANAGER_INTERFACE = "zwlr_virtual_pointer_manager_v1"
WHEEL_STEP = 15


def fixed(value):
    return int(value * 256)


def string(text):
    data = text.encode() + b"\0"
    return struct.pack("=I", len(data)) + data + b"\0" * (-len(data) % 4)


class Pointer:
    def __init__(self, width, height):
        self.extent = (width, height)
        self.position = (0, 0)
        self.socket = socket.socket(socket.AF_UNIX)
        self.socket.connect(os.path.join(os.environ["XDG_RUNTIME_DIR"], os.environ["WAYLAND_DISPLAY"]))
        self.send(DISPLAY, 1, struct.pack("=I", REGISTRY))
        self.send(DISPLAY, 0, struct.pack("=I", SYNC))
        name = self.find_manager()
        self.send(REGISTRY, 0, struct.pack("=I", name) + string(MANAGER_INTERFACE) + struct.pack("=II", 1, MANAGER))
        self.send(MANAGER, 0, struct.pack("=II", 0, POINTER))

    def send(self, target, opcode, payload=b""):
        self.socket.sendall(struct.pack("=II", target, (8 + len(payload)) << 16 | opcode) + payload)

    def receive(self, size):
        data = b""
        while len(data) < size:
            data += self.socket.recv(size - len(data))
        return data

    def find_manager(self):
        found = None
        while True:
            sender, header = struct.unpack("=II", self.receive(8))
            payload = self.receive((header >> 16) - 8)
            if sender == SYNC:
                if found is None:
                    raise SystemExit("pointer: the compositor has no virtual pointers")
                return found
            if sender == REGISTRY and header & 0xFFFF == 0:
                name, length = struct.unpack_from("=II", payload)
                if payload[8 : 8 + length - 1].decode() == MANAGER_INTERFACE:
                    found = name

    def event(self, opcode, *values):
        now = int(time.monotonic() * 1000) & 0xFFFFFFFF
        self.send(POINTER, opcode, struct.pack(f"={len(values) + 1}i", now & 0x7FFFFFFF, *values))
        self.send(POINTER, 4)

    def move(self, x, y):
        self.position = (x, y)
        self.event(1, x, y, *self.extent)

    def button(self, name, pressed):
        self.event(2, BUTTONS[name], int(pressed))

    def click(self, name):
        self.button(name, True)
        time.sleep(0.03)
        self.button(name, False)

    def drag(self, x, y):
        start = self.position
        self.button("left", True)
        for step in range(1, 5):
            time.sleep(0.03)
            self.move(*(a + (b - a) * step // 4 for a, b in zip(start, (x, y))))
        self.button("left", False)

    def scroll(self, steps):
        for _ in range(abs(steps)):
            direction = 1 if steps > 0 else -1
            self.event(7, 0, fixed(WHEEL_STEP * direction), direction)
            time.sleep(0.03)


if __name__ == "__main__":
    pointer = Pointer(int(sys.argv[1]), int(sys.argv[2]))
    for line in sys.stdin:
        action, *arguments = line.split()
        getattr(pointer, action)(*(argument if argument in BUTTONS else int(argument) for argument in arguments))
