#!/usr/bin/env python3
"""Measure scroll FPS of the tinymist preview page via headless Chrome + CDP.
Stdlib only. Usage: bench_scroll.py <preview-url> [chrome-profile-dir]
Prints one JSON line: {frames, ms, fps, jank50, maxGap, scrollH, bodyLen}.
See docs/BENCHMARK.md for the protocol this implements."""
import base64
import hashlib
import json
import os
import socket
import struct
import subprocess
import sys
import time
import urllib.request

CDP_PORT = 9333


def ws_connect(host, port, path):
    s = socket.create_connection((host, port), timeout=10)
    key = base64.b64encode(os.urandom(16)).decode()
    req = (
        f"GET {path} HTTP/1.1\r\nHost: {host}:{port}\r\nUpgrade: websocket\r\n"
        f"Connection: Upgrade\r\nSec-WebSocket-Key: {key}\r\n"
        "Sec-WebSocket-Version: 13\r\n\r\n"
    )
    s.sendall(req.encode())
    resp = b""
    while b"\r\n\r\n" not in resp:
        chunk = s.recv(4096)
        if not chunk:
            raise RuntimeError("ws handshake failed")
        resp += chunk
    if b"101" not in resp.split(b"\r\n", 1)[0]:
        raise RuntimeError(f"ws handshake refused: {resp[:120]!r}")
    return s


def ws_send(s, obj):
    data = json.dumps(obj).encode()
    mask = os.urandom(4)
    frame = bytearray([0x81, 0x80 | len(data)] if len(data) < 126 else [0x81, 0x80 | 126])
    if len(data) >= 126:
        frame += struct.pack("!H", len(data))
    frame += mask
    frame += bytes(b ^ mask[i % 4] for i, b in enumerate(data))
    s.sendall(frame)


def ws_recv(s, timeout=30):
    s.settimeout(timeout)
    buf = b""

    def read(n):
        nonlocal buf
        while len(buf) < n:
            chunk = s.recv(65536)
            if not chunk:
                raise RuntimeError("ws closed")
            buf += chunk
        out, buf = buf[:n], buf[n:]
        return out

    payload = b""
    while True:
        hdr = read(2)
        fin = hdr[0] & 0x80
        op = hdr[0] & 0x0F
        ln = hdr[1] & 0x7F
        if ln == 126:
            ln = struct.unpack("!H", read(2))[0]
        elif ln == 127:
            ln = struct.unpack("!Q", read(8))[0]
        if hdr[1] & 0x80:
            read(4)  # server must not mask; ignore if present
        if op == 0x8:
            raise RuntimeError("ws close frame")
        if op == 0x9:  # ping -> pong
            ws_send_pong(s)
            continue
        chunk = read(ln) if ln else b""
        if op == 0x1 or op == 0x0:
            payload += chunk
        if fin:
            if op == 0x1 or (op == 0x0 and payload):
                return json.loads(payload.decode())
            payload = b""
            if op == 0x2:
                continue


def ws_send_pong(s):
    s.sendall(bytes([0x8A, 0x80]) + os.urandom(4))


EXPR = """(async () => {
  const sleep = ms => new Promise(r => setTimeout(r, ms));
  const tallest = () => [...document.querySelectorAll('*')].reduce(
    (a, e) => ((e.scrollHeight - (e.clientHeight || 0)) >
               (a.scrollHeight - (a.clientHeight || 0)) ? e : a),
    document.body);
  // wait for a tall scrollable region (the doc canvas) up to 20s
  const t0 = performance.now();
  let sc = tallest();
  while ((sc.scrollHeight - (sc.clientHeight || 0)) < 3000) {
    if (performance.now() - t0 > 20000)
      return {error: 'no-content', bodyLen: document.body.innerHTML.length};
    await sleep(200);
    sc = tallest();
  }
  sc.scrollTop = 0;
  await sleep(500);
  const H = sc.scrollHeight - sc.clientHeight;
  let frames = 0, last = performance.now();
  const start = last;
  let jank = 0, maxGap = 0;
  await new Promise(done => {
    function tick(t) {
      frames++;
      const gap = t - last; last = t;
      if (gap > maxGap) maxGap = gap;
      if (gap > 50) jank++;
      const p = Math.min(1, (t - start) / 2500);
      sc.scrollTop = H * p;
      if (p < 1) requestAnimationFrame(tick); else done();
    }
    requestAnimationFrame(tick);
  });
  const ms = performance.now() - start;
  return {frames, ms: Math.round(ms), fps: +(frames / (ms / 1000)).toFixed(1),
          jank50: jank, maxGap: Math.round(maxGap), scrollH: H,
          bodyLen: document.body.innerHTML.length};
})()"""


def main():
    url = sys.argv[1]
    profile = sys.argv[2] if len(sys.argv) > 2 else "/tmp/chrome-fps"
    chrome = (
        "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"
    )
    proc = subprocess.Popen(
        [chrome, "--headless=new", "--disable-gpu", "--no-first-run",
         f"--user-data-dir={profile}",
         f"--remote-debugging-port={CDP_PORT}", "about:blank"],
        stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
    )
    try:
        # wait for CDP
        targets = None
        for _ in range(50):
            try:
                with urllib.request.urlopen(
                    f"http://127.0.0.1:{CDP_PORT}/json/list", timeout=3
                ) as r:
                    targets = json.loads(r.read().decode())
                break
            except Exception:
                time.sleep(0.2)
        if not targets:
            print(json.dumps({"error": "no-cdp"}))
            return
        page = next(
            (t for t in targets
             if t.get("type") == "page" and "devtools" not in t.get("url", "")),
            None,
        )
        if not page:
            print(json.dumps({"error": "no-page-target", "targets": len(targets)}))
            return
        ws_url = page["webSocketDebuggerUrl"]
        hostport, path = ws_url.split("ws://", 1)[1].split("/", 1)
        host, port = hostport.split(":")
        s = ws_connect(host, int(port), "/" + path)
        ws_send(s, {"id": 1, "method": "Page.navigate", "params": {"url": url}})
        # wait for navigate ack (ignore events)
        while True:
            m = ws_recv(s)
            if m.get("id") == 1:
                break
        ws_send(s, {"id": 2, "method": "Runtime.evaluate",
                    "params": {"expression": EXPR, "awaitPromise": True,
                               "returnByValue": True}})
        attempt_note = ""
        value = None
        for _attempt in range(3):
            ws_send(s, {"id": 2, "method": "Runtime.evaluate",
                        "params": {"expression": EXPR, "awaitPromise": True,
                                   "returnByValue": True}})
            while True:
                m = ws_recv(s, timeout=60)
                if m.get("id") == 2:
                    break
            res = m.get("result", {}).get("result", {})
            if m.get("result", {}).get("wasThrown", res.get("wasThrown", False)):
                attempt_note = str(res.get("description", "?"))[:160]
                time.sleep(2)
                continue
            value = res.get("value", "MISSING")
            if isinstance(value, dict) and value.get("frames"):
                break
            attempt_note = json.dumps(value)[:160]
            time.sleep(2)
        if isinstance(value, dict) and value.get("frames"):
            print(json.dumps(value))
        else:
            print(json.dumps({"error": "no-valid-run", "last": attempt_note}))
        s.close()
    finally:
        proc.terminate()
        try:
            proc.wait(timeout=5)
        except subprocess.TimeoutExpired:
            proc.kill()


if __name__ == "__main__":
    main()
