#!/usr/bin/env python3
"""Picker Agent: lets your Picker move the mouse and type on THIS computer.

It also runs the steps you approve on the website (open a site or app, keys,
typing, reading the text on the screen). Use --no-screen to forbid screen reading.

Run it only on computers you own. Needs:  pip install pynput
Start:  python picker_agent.py            (finds Picker by itself)
        python picker_agent.py 192.168.1.50
Stop with Ctrl+C.
"""
import argparse, configparser, difflib, hashlib, hmac, json, os, platform, re, secrets, shutil, socket, subprocess, sys
import queue, tempfile, threading, time, urllib.error, urllib.request, webbrowser

PORT = 81
FROZEN = getattr(sys, "frozen", False)                     # packed into one file inside the installed app
HERE = sys._MEIPASS if FROZEN else os.path.dirname(os.path.abspath(__file__))
OS_NAME = {"Windows": "Windows", "Darwin": "macOS"}.get(platform.system(), "Linux")

# app name -> what to start on (Windows, macOS, Linux)
APPS = {
    "notepad": ("notepad", "TextEdit", "gnome-text-editor gedit mousepad kate"),
    "calculator": ("calc", "Calculator", "gnome-calculator kcalc galculator"),
    "explorer": ("explorer", "Finder", "nautilus thunar dolphin"),
    "paint": ("mspaint", "Preview", "pinta kolourpaint"),
    "settings": ("ms-settings:", "System Settings", "gnome-control-center xfce4-settings-manager"),
    "chrome": ("chrome", "Google Chrome", "google-chrome chromium chromium-browser"),
    "edge": ("msedge", "Microsoft Edge", "microsoft-edge"),
    "firefox": ("firefox", "Firefox", "firefox"),
    "spotify": ("spotify:", "Spotify", "spotify"),
    "word": ("winword", "Microsoft Word", "libreoffice"),
    "excel": ("excel", "Microsoft Excel", "libreoffice"),
    "powerpoint": ("powerpnt", "Microsoft PowerPoint", "libreoffice"),
}


def is_laptop():
    try:
        system = platform.system()
        if system == "Windows":
            import ctypes

            class Power(ctypes.Structure):
                _fields_ = [("ac", ctypes.c_byte), ("flag", ctypes.c_ubyte), ("pct", ctypes.c_ubyte),
                            ("r", ctypes.c_byte), ("life", ctypes.c_ulong), ("full", ctypes.c_ulong)]
            p = Power()
            ctypes.windll.kernel32.GetSystemPowerStatus(ctypes.byref(p))
            return p.flag != 128 and p.flag != 255          # 128 = no battery
        if system == "Linux":
            return any(n.startswith("BAT") for n in os.listdir("/sys/class/power_supply"))
        if system == "Darwin":
            return "InternalBattery" in subprocess.run(["pmset", "-g", "batt"], capture_output=True, text=True).stdout
    except Exception:
        pass
    return False


class LastWindow:
    """Windows: remembers the window you used last that is not Picker, so keys go there and not to the chat."""
    def __init__(self):
        self.hwnd = None
        if OS_NAME != "Windows":
            return
        import ctypes
        from ctypes import wintypes
        u = self.u = ctypes.WinDLL("user32")
        self.ctypes = ctypes
        u.GetForegroundWindow.restype = wintypes.HWND
        u.GetWindowTextW.argtypes = [wintypes.HWND, wintypes.LPWSTR, ctypes.c_int]
        u.GetWindowLongW.argtypes = [wintypes.HWND, ctypes.c_int]
        for f in (u.IsWindow, u.IsIconic, u.SetForegroundWindow):
            f.argtypes = [wintypes.HWND]
        u.ShowWindow.argtypes = [wintypes.HWND, ctypes.c_int]
        threading.Thread(target=self.watch, daemon=True).start()

    def ours(self, hwnd):
        """The Picker tab, this program, or a window that stays on top (the pop-up chat, the taskbar)."""
        title = self.ctypes.create_unicode_buffer(256)
        self.u.GetWindowTextW(hwnd, title, 256)
        topmost = self.u.GetWindowLongW(hwnd, -20) & 0x8
        return bool(topmost) or not title.value or "picker" in title.value.casefold()

    def watch(self):
        while True:
            hwnd = self.u.GetForegroundWindow()
            if hwnd and not self.ours(hwnd):
                self.hwnd = hwnd
            time.sleep(0.2)

    def back(self, keyboard, alt):
        if not self.hwnd or not self.u.IsWindow(self.hwnd):
            return
        now = self.u.GetForegroundWindow()
        if now and not self.ours(now):
            return
        keyboard.press(alt)          # Windows lets a background program switch windows only around a key press
        try:
            if self.u.IsIconic(self.hwnd):
                self.u.ShowWindow(self.hwnd, 9)
            self.u.SetForegroundWindow(self.hwnd)
        finally:
            keyboard.release(alt)
        time.sleep(0.25)


class DryRun:
    """Prints what would happen. Used for testing."""
    def handle(self, line):
        print("event:", line, flush=True)

    def step(self, step, allow_screen):
        print("step:", json.dumps(step, ensure_ascii=False), flush=True)
        return "dry run screen text" if step.get("do") == "read_screen" else ""


class Control:
    def __init__(self):
        try:
            from pynput import keyboard, mouse
        except ImportError:
            sys.exit("pynput is missing. Run:  pip install pynput")
        self.mouse, self.keyboard = mouse.Controller(), keyboard.Controller()
        self.button = {"L": mouse.Button.left, "R": mouse.Button.right}
        k = self.Key = keyboard.Key
        self.keys = {"ENTER": k.enter, "BACKSPACE": k.backspace, "TAB": k.tab, "ESC": k.esc}
        self.last = LastWindow()

    def shortcut(self, system, name):
        k = self.Key
        if name == "lock" and system == "win":          # Win+L cannot be faked
            import ctypes
            ctypes.windll.user32.LockWorkStation()
            return
        mod = k.cmd if system == "mac" else k.ctrl
        combos = {"copy": (mod, "c"), "paste": (mod, "v"), "cut": (mod, "x"), "undo": (mod, "z"), "all": (mod, "a"),
                  "switch": (k.cmd if system == "mac" else k.alt, k.tab),
                  "desktop": (k.f11,) if system == "mac" else (k.cmd, "d"),
                  "lock": (k.ctrl, k.cmd, "q") if system == "mac" else (k.cmd, "l")}
        keys = combos.get(name, ())
        for key in keys:
            self.keyboard.press(key)
        for key in reversed(keys):
            self.keyboard.release(key)

    def named_key(self, name):
        if len(name) == 1:
            return name
        k = self.Key
        other = {"win": "cmd", "pageup": "page_up", "pagedown": "page_down", "playpause": "media_play_pause",
                 "nexttrack": "media_next", "volumeup": "media_volume_up", "volumedown": "media_volume_down",
                 "mute": "media_volume_mute", "ctrl": "cmd" if OS_NAME == "macOS" else "ctrl"}
        key = getattr(k, other.get(name, name), None)
        if key is None:
            raise ValueError(f"this computer has no '{name}' key")
        return key

    def combo(self, text):
        parts = text.lower().split("+")
        if parts[-1] in ("r", "x") and "win" in parts:
            raise ValueError("that shortcut is not allowed")
        keys = [self.named_key(p) for p in parts]
        done = []
        try:
            for key in keys:
                self.keyboard.press(key)
                done.append(key)
        finally:
            for key in reversed(done):
                self.keyboard.release(key)

    overlay, points = None, []

    def hide_numbers(self):
        if self.overlay and self.overlay.poll() is None:
            self.overlay.terminate()
        self.overlay, self.points = None, []

    def show_numbers(self):
        if OS_NAME != "Windows":
            raise ValueError("Numbers on the screen work on Windows only")
        import ctypes
        ctypes.windll.user32.SetProcessDPIAware()
        self.hide_numbers()
        r = subprocess.run(["powershell", "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File",
                            os.path.join(HERE, "ui_click.ps1"), "-Points"], capture_output=True, text=True, timeout=40)
        self.points = [tuple(map(int, line.split(","))) for line in r.stdout.split()
                       if re.fullmatch(r"-?\d+,-?\d+,\d+,\d+", line)]
        if not self.points:
            raise ValueError("I found nothing to number")
        program = [sys.executable, "--overlay"] if FROZEN else [sys.executable, os.path.join(HERE, "numbers_overlay.py")]
        self.overlay = subprocess.Popen(program + [json.dumps(self.points)],
                                        creationflags=subprocess.CREATE_NO_WINDOW)

    def click_number(self, n):
        if not (self.overlay and self.overlay.poll() is None and 0 < n <= len(self.points)):
            raise ValueError("That number is not on the screen. Say show numbers.")
        x, y, w, h = self.points[n - 1]
        self.hide_numbers()
        time.sleep(0.2)
        self.mouse.position = (x + w // 2, y + h // 2)
        self.mouse.click(self.button["L"])

    def click_on(self, text, kind, n):
        """Clicks the item with this name, or the Nth video/link/button in the front window."""
        if OS_NAME != "Windows":
            raise ValueError("Clicking on the screen works on Windows only")
        text = text.lstrip("-/ ")[:100]
        kind = kind if kind in ("any", "video", "link", "button") else "any"
        n = str(max(1, min(30, n)))
        ps = ["powershell", "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File"]
        args = ["-Kind", kind, "-N", n] + (["-Name", text] if text else [])
        r = subprocess.run(ps + [os.path.join(HERE, "ui_click.ps1")] + args, capture_output=True, timeout=40)
        out = r.stdout.decode("utf-8", "replace").strip()
        if r.returncode == 0 and out != "NOTFOUND":
            return
        if r.returncode:
            print(r.stderr.decode("utf-8", "replace"))
        if text:                                    # not a real control: look for the written text
            with tempfile.TemporaryDirectory() as tmp:
                r = subprocess.run(ps + [os.path.join(HERE, "screen_ocr.ps1"), os.path.join(tmp, "s.png"),
                                         "-Find", text, "-N", n], capture_output=True, timeout=30)
            xy = r.stdout.decode("utf-8", "replace").split()
            if r.returncode == 0 and len(xy) == 2:
                self.mouse.position = (int(xy[0]), int(xy[1]))
                time.sleep(0.1)
                self.mouse.click(self.button["L"])
                return
            if n == "1":                            # a typing or hearing mistake: take the closest name
                close = closest(text, list_buttons())
                if close:
                    r = subprocess.run(ps + [os.path.join(HERE, "ui_click.ps1"), "-Kind", kind, "-Name", close],
                                       capture_output=True, timeout=40)
                    if r.returncode == 0 and r.stdout.decode("utf-8", "replace").strip() != "NOTFOUND":
                        print(f"'{text}' was not there, clicked '{close}'", flush=True)
                        return
        raise ValueError("I could not find that on the screen")

    def step(self, step, allow_screen):
        """One approved step from the website. Checked again here: there is no way to run a command."""
        do = step.get("do")
        if do in ("show_numbers", "click_number", "keys", "type", "click", "read_screen") and step.get("combo") not in ("alt+tab", "win+d"):
            self.last.back(self.keyboard, self.Key.alt)
        if do == "show_numbers":
            self.show_numbers()
        elif do == "hide_numbers":
            self.hide_numbers()
        elif do == "click_number":
            self.click_number(int(step.get("n", 0)))
        elif do == "open_url":
            url = str(step.get("url", ""))
            if not re.match(r"https?://", url):
                raise ValueError("only web addresses can be opened")
            open_url(url, str(step.get("browser") or "chrome"))
        elif do == "open_app":
            app = str(step.get("app", ""))
            if not (step.get("focus") is True and focus_app(app)):
                open_app(app)
        elif do == "click":
            self.click_on(str(step.get("text", "")), str(step.get("kind", "any")), int(step.get("n", 1)))
        elif do == "keys":
            self.combo(str(step.get("combo", "")))
        elif do == "type":
            # one letter at a time: some programs (Windows 11 Notepad) garble text that arrives all at once
            for c in str(step.get("text", ""))[:300]:
                if c.isprintable():
                    self.keyboard.type(c)
                    time.sleep(0.03)
        elif do == "wait":
            time.sleep(max(0, min(5000, int(step.get("ms", 500)))) / 1000)
        elif do == "read_screen":
            if not allow_screen:
                raise ValueError("Screen reading is turned off on this computer (--no-screen)")
            return read_screen()
        else:
            raise ValueError("unknown step")
        return ""

    def handle(self, line):
        kind, _, rest = line.partition(" ")
        if kind == "M":
            x, y = (max(-999, min(999, int(v))) for v in rest.split())
            self.mouse.move(x, y)
        elif kind == "C" and rest in self.button:
            self.mouse.click(self.button[rest])
        elif kind == "B" and rest in ("0", "1"):
            (self.mouse.press if rest == "1" else self.mouse.release)(self.button["L"])
        elif kind == "S":
            self.mouse.scroll(0, max(-20, min(20, int(rest))))
        elif kind == "H":
            self.shortcut(*rest.split())
        elif kind == "K" and rest in self.keys:
            self.keyboard.press(self.keys[rest])
            self.keyboard.release(self.keys[rest])
        elif kind == "T":
            self.keyboard.type("".join(c for c in rest if c.isprintable()))


BROWSERS = {"chrome": ("chrome.exe", "Google Chrome", "google-chrome chromium chromium-browser"),
            "edge": ("msedge.exe", "Microsoft Edge", "microsoft-edge"),
            "firefox": ("firefox.exe", "Firefox", "firefox")}
# never started from a voice or AI command: they can run anything or change the system
BLOCKED_APP = re.compile(r"cmd\.exe|command prompt|powershell|terminal|regedit|registry|wsl|ubuntu|bash|python|"
                         r"mmc\.exe|\.msc|task scheduler|uninstall|kaldır|komut istemi|kayıt defteri", re.I)


def open_url(url, browser):
    """Opens in Chrome (or the named browser); the default browser if that one is missing."""
    win, mac, linux = BROWSERS.get(browser, BROWSERS["chrome"])
    try:
        if OS_NAME == "Windows":
            os.startfile(win, "open", url)          # needs Python 3.10+
            return
        if OS_NAME == "macOS":
            subprocess.run(["open", "-a", mac, url], check=True)
            return
        path = next((p for p in map(shutil.which, linux.split()) if p), None)
        if path:
            subprocess.Popen([path, url], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, start_new_session=True)
            return
    except (OSError, TypeError, subprocess.CalledProcessError):
        pass
    webbrowser.open(url)


def plain(name):
    return "".join(c for c in name.casefold() if c.isalnum())


def start_menu():
    """Every app in the Windows Start menu as (name, id)."""
    cmd = "[Console]::OutputEncoding=[Text.Encoding]::UTF8; Get-StartApps | ConvertTo-Json -Compress"
    r = subprocess.run(["powershell", "-NoProfile", "-NonInteractive", "-Command", cmd], capture_output=True, timeout=20)
    data = json.loads(r.stdout.decode("utf-8-sig", "replace") or "[]")
    return [(a["Name"], a["AppID"]) for a in (data if isinstance(data, list) else [data])]


def find_app(wanted, apps):
    """Exact name first, then a name that starts with it, then one that contains it."""
    w = plain(wanted)
    safe = [(n, i) for n, i in apps if not BLOCKED_APP.search(n + " " + i)]
    for test in (lambda n: n == w, lambda n: n.startswith(w), lambda n: len(w) > 2 and w in n):
        hits = sorted((a for a in safe if w and test(plain(a[0]))), key=lambda a: len(a[0]))
        if hits:
            return hits[0]
    return None


def focus_app(app):
    """Brings an already open window to the front (Windows). False: not found, so open the app."""
    if OS_NAME != "Windows" or BLOCKED_APP.search(app):
        return False
    script = ("$p = Get-Process | Where-Object { $_.MainWindowHandle -ne 0 -and ($_.ProcessName -eq $env:PICKER_APP "
              "-or $_.MainWindowTitle -like ('*' + $env:PICKER_APP + '*')) } | Select-Object -First 1; "
              "if ($p -and (New-Object -ComObject WScript.Shell).AppActivate($p.Id)) { exit 0 }; exit 1")
    try:
        return subprocess.run(["powershell", "-NoProfile", "-NonInteractive", "-Command", script], timeout=20,
                              env={**os.environ, "PICKER_APP": app}, capture_output=True).returncode == 0
    except (OSError, subprocess.SubprocessError):
        return False


def open_app(app):
    win, mac, linux = APPS.get(app.lower(), (None, app, app.lower()))
    try:
        if OS_NAME == "Windows":
            if win:
                try:
                    os.startfile(win)
                    return
                except OSError:
                    pass                            # fall back to the Start menu
            hit = find_app(app, start_menu())
            if not hit:
                raise OSError("not in the Start menu")
            os.startfile("shell:AppsFolder\\" + hit[1])
        elif OS_NAME == "macOS":
            if BLOCKED_APP.search(mac):
                raise OSError("blocked")
            subprocess.run(["open", "-a", mac], check=True)
        else:
            path = None if BLOCKED_APP.search(linux) else next((p for p in map(shutil.which, linux.split()) if p), None)
            if not path or (app.lower() not in APPS):
                raise OSError("not installed")
            subprocess.Popen([path], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, start_new_session=True)
    except (OSError, ValueError, subprocess.SubprocessError):
        raise ValueError(f"I could not open {app}. Is it installed?")


def list_buttons():
    """Names of the buttons and links in the front window (Windows)."""
    try:
        r = subprocess.run(["powershell", "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File",
                            os.path.join(HERE, "ui_click.ps1"), "-List"], capture_output=True, timeout=20)
        return [x.strip() for x in r.stdout.decode("utf-8", "replace").splitlines() if x.strip()] if not r.returncode else []
    except (OSError, subprocess.SubprocessError):
        return []


def closest(wanted, names):
    """A very similar name only. The first letter must agree, so 'follow' never becomes 'unfollow'."""
    known = {n.casefold(): n for n in names if n[:1].casefold() == wanted[:1].casefold()}
    hit = difflib.get_close_matches(wanted.casefold(), list(known), n=1, cutoff=0.8)
    return known[hit[0]] if hit else ""


def read_screen():
    """Returns the text on the screen. The picture stays on this computer and is deleted."""
    with tempfile.TemporaryDirectory() as tmp:
        shot = os.path.join(tmp, "screen.png")
        if OS_NAME == "Windows":
            # the text reader built into Windows 10/11
            r = subprocess.run(["powershell", "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File",
                                os.path.join(HERE, "screen_ocr.ps1"), shot], capture_output=True, timeout=30)
            if r.returncode:
                print(r.stderr.decode("utf-8", "replace"))
                raise ValueError("Windows could not read the screen (see the agent window)")
            text = r.stdout.decode("utf-8", "replace").strip()
            buttons = " | ".join(list_buttons())[:1000]
            if buttons:
                text = f"BUTTONS AND LINKS: {buttons}\nTEXT:\n{text}"
            return text[:3000]
        if not shutil.which("tesseract"):
            raise ValueError("Install tesseract to read the screen on this computer")
        if OS_NAME == "macOS":
            subprocess.run(["screencapture", "-x", shot], check=True, timeout=20)
        else:
            try:
                from PIL import ImageGrab
                ImageGrab.grab().save(shot)
            except Exception:
                raise ValueError("Screenshot failed. Run: pip install pillow")
        r = subprocess.run(["tesseract", shot, "stdout"], capture_output=True, timeout=30)
        return r.stdout.decode("utf-8", "replace").strip()[:3000]


def run_job(job, control, allow_screen):
    result = {"id": job.get("id"), "ok": True, "message": "", "screen": ""}
    try:
        for step in job.get("steps", [])[:8]:
            text = control.step(step, allow_screen)
            if text:
                result["screen"] = text
            time.sleep(0.3)
    except Exception as e:
        result.update(ok=False, message=str(e)[:300])
        print("failed:", e, flush=True)
    return result


def cloud(site, code, key, name, control, allow_screen):
    """Asks the website for approved jobs."""
    result, wait, last = None, 2, ""
    while True:
        try:
            body = json.dumps({"name": name, "os": OS_NAME, "result": result}).encode()
            req = urllib.request.Request(site + "/api/agent", data=body, headers={
                "Content-Type": "application/json", "X-Picker-Code": code, "X-Agent-Key": key, "User-Agent": "PickerAgent"})
            with urllib.request.urlopen(req, timeout=30) as r:
                reply = json.load(r)
            result = None
            if last != "ok":
                print("Website connected: approved AI steps will run here.", flush=True)
                last = "ok"
            wait = max(1, min(60, int(reply.get("wait", 10))))
            if reply.get("job"):
                result = run_job(reply["job"], control, allow_screen)
                continue
        except (OSError, ValueError) as e:
            msg = "key refused, download picker_agent.ini again" if getattr(e, "code", 0) == 401 else str(e)
            if msg != last:
                print("website:", msg, flush=True)
                last = msg
            wait = 10
        time.sleep(wait)


def proof(key, nonce):
    return hashlib.sha1((key + nonce).encode()).hexdigest()


# ---------------- inside the Picker app (PICKER_APP=1) ----------------
# The app writes one JSON line per request on our input; lines that start with "@" are our answers.
# No website is involved: jobs come from the app, and Picker is reached directly on the local network.
class App:
    def __init__(self):
        self.sock, self.lock, self.host = None, threading.Lock(), ""
        self.jobs = queue.Queue()

    def emit(self, **msg):
        with self.lock:
            sys.stdout.write("\n@" + json.dumps(msg) + "\n")     # one write, so log lines cannot split it
            sys.stdout.flush()

    def to_picker(self, line):
        line = str(line).replace("\r", " ").replace("\n", " ")
        sock = self.sock
        try:
            if sock:
                sock.sendall((line + "\n").encode())
        except OSError:
            pass                                            # the reader notices and reconnects

    def read(self):
        """Ends the program when the app closes our input."""
        buf = b""
        try:
            while True:
                chunk = os.read(0, 4096)
                if not chunk:
                    break
                buf += chunk
                while b"\n" in buf:
                    line, buf = buf.split(b"\n", 1)
                    try:
                        msg = json.loads(line.decode("utf-8"))
                        if msg.get("t") == "job":
                            self.jobs.put(msg)
                        elif msg.get("t") == "picker":
                            self.to_picker(msg.get("line", ""))
                        elif msg.get("t") == "host":
                            self.host = str(msg.get("host", ""))
                    except (ValueError, AttributeError) as e:
                        print("bad request:", e, flush=True)
        finally:
            os._exit(0)

    def work(self, control, allow_screen):
        while True:
            job = self.jobs.get()                           # one at a time, never two at once
            self.emit(t="result", result=run_job(job, control, allow_screen))


def session(host, key, name, control, app=None):
    with socket.create_connection((host, PORT), timeout=5) as s:
        s.settimeout(15)                                    # Picker pings every 5 s
        f = s.makefile("r", encoding="utf-8", errors="replace", newline="\n")
        mine = secrets.token_hex(8)
        kind = "laptop" if is_laptop() else "desktop"
        s.sendall(f"HELLO {kind} {mine} {name}\n".encode())
        reply = f.readline().split()
        # Never accept input from anything that does not know our key.
        if len(reply) != 3 or reply[0] != "OK" or not hmac.compare_digest(reply[1], proof(key, mine)):
            raise ConnectionError("this is not your Picker (the key does not match)")
        s.sendall(f"AUTH {proof(key, reply[2])}\n".encode())
        print(f"Connected to Picker at {host} as {name} ({kind}).", flush=True)
        if app:
            s.settimeout(30)
            app.sock = s
            s.sendall(b"APP\n")
            app.emit(t="picker", on=True, host=host)
        try:
          for line in f:
            line = line.rstrip("\n")
            if app and line.startswith("J "):               # a message for the app, not a mouse or key event
                try:
                    app.emit(**json.loads(line[2:]))
                except (ValueError, TypeError) as e:
                    print("skipped:", e)
            elif line != "P":
                try:
                    control.handle(line)
                except Exception as e:                      # one bad event must not stop the agent
                    print("skipped:", e)
        finally:
            control.handle("B 0")                           # never leave the button held down
            if app:
                app.sock = None
                app.emit(t="picker", on=False, host=host)
    raise ConnectionError("connection closed")


def parent_watch():
    """The app holds our input open. When it closes, or the app dies, stop too."""
    try:
        while os.read(0, 1024):          # not sys.stdin: its lock would crash the exit
            pass
    finally:
        os._exit(0)


def main():
    if sys.argv[1:2] == ["--overlay"]:
        import runpy
        sys.argv = ["numbers_overlay.py", sys.argv[2]]
        runpy.run_path(os.path.join(HERE, "numbers_overlay.py"), run_name="__main__")
        return
    for out in (sys.stdout, sys.stderr):
        if out:
            out.reconfigure(encoding="utf-8", errors="replace", line_buffering=True)
    app = App() if os.environ.get("PICKER_APP") else None
    if os.environ.get("PICKER_PARENT") and not app:
        threading.Thread(target=parent_watch, daemon=True).start()
    ap = argparse.ArgumentParser(description="Picker Agent")
    ap.add_argument("host", nargs="?", help="Picker address (default: try the Picker network, then picker.local)")
    ap.add_argument("--name", default=platform.node().split(".")[0][:15] or "Computer")
    ap.add_argument("--dry-run", action="store_true", help="only print the events")
    ap.add_argument("--no-screen", action="store_true", help="never read the screen")
    args = ap.parse_args()

    cfg = configparser.ConfigParser()
    cfg.read(os.path.join(HERE, "picker_agent.ini"))
    if os.environ.get("PICKER_KEY"):                        # started by the Picker app
        cfg.read_dict({"picker": {k: os.environ.get("PICKER_" + k.upper(), "") for k in ("key", "code", "site")}})
    key = cfg.get("picker", "key", fallback="")
    if len(key) < 16 and not app:
        sys.exit("Put the AGENT_KEY from the ESP code into picker_agent.ini")

    control = DryRun() if args.dry_run else Control()
    site = cfg.get("picker", "site", fallback="").rstrip("/")
    code = cfg.get("picker", "code", fallback="")
    if app:
        app.host = os.environ.get("PICKER_HOST", "")
        threading.Thread(target=app.read, daemon=True).start()
        threading.Thread(target=app.work, args=(control, not args.no_screen), daemon=True).start()
        app.emit(t="ready", os=OS_NAME)
    elif code and re.match(r"https://|http://(localhost|127\.0\.0\.1)[:/]?", site):
        threading.Thread(target=cloud, args=(site, code, key, args.name, control, not args.no_screen), daemon=True).start()
    else:
        print("AI control is off: download a new picker_agent.ini from the website (Account tab).")
    hosts = [args.host] if args.host else ["192.168.4.1", "picker.local"]
    print("Looking for Picker... (open PickAI on the device)")
    last = ""
    while True:
        extra = app.host if app else ""                     # the address the app knows, tried first
        for host in ([extra] if extra else []) + [h for h in hosts if h != extra]:
            if len(key) < 16:                               # not paired yet: computer control still works
                break
            try:
                session(host, key, args.name, control, app)
            except (OSError, ConnectionError) as e:
                msg = str(e)
                if ("key does not match" in msg or "closed" in msg) and msg != last:
                    print(f"{host}: {msg}")
                    last = msg
        time.sleep(2)


if __name__ == "__main__":
    try:
        main()
    except KeyboardInterrupt:
        pass
