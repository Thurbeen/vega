import contextlib
import http.server
import json
import os
import re
import select
import shutil
import socket
import ssl
import subprocess
import tempfile
import threading
import time
import unittest
import xml.etree.ElementTree as ET
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
APK = Path(os.environ.get("VEGA_APK", ROOT / "build/outputs/apk/debug/vega-debug.apk"))
ADB = os.environ.get("ADB", "adb")
APP = "io.github.thurbeen.vega"
NOTIFY = "android.permission.POST_NOTIFICATIONS"
PATIENCE = 60
SHOTS = os.environ.get("VEGA_SHOTS")
PAGE = b"""<!doctype html><meta name="viewport" content="width=device-width">
<body style="margin:0"><a id="out" href="http://localhost:9/elsewhere" style="display:block;height:100vh">out</a>
<input id="files" type="file" multiple hidden onchange="for (const f of this.files) fetch('/took?' + f.name, {method: 'POST', body: f})">
<button onclick="files.click()" style="position:fixed;bottom:0;left:0;width:200px;height:80px">add</button>
<script>fetch("/shown?" + innerWidth + "x" + innerHeight)
fetch("/named?" + location.hash.slice(1))
document.onkeydown = () => fetch("/key")</script>"""


def adb(*args, check=True, typed=None):
    ran = subprocess.run([ADB, *args], input=typed, capture_output=True, text=True, timeout=120)
    if check and ran.returncode:
        raise AssertionError(f"adb {args}: {ran.stdout}{ran.stderr}")
    return ran.stdout


def until(found, what, patience=PATIENCE):
    end = time.monotonic() + patience
    while time.monotonic() < end:
        value = found()
        if value:
            return value
        time.sleep(0.3)
    with contextlib.suppress(subprocess.SubprocessError, UnicodeDecodeError, OSError):
        keep_what_the_app_did(what)
    raise AssertionError(f"never seen: {what}\non screen: {texts()}")


def keep_what_the_app_did(what):
    if SHOTS:
        stacks = adb("shell", f"su 0 debuggerd -j $(pidof {APP})", check=False)
        activities = adb("shell", "dumpsys", "activity", "activities", check=False)
        log = adb("logcat", "-d", check=False)
        name = re.sub(r"\W+", "_", what)
        Path(SHOTS, f"never_seen_{name}_{time.time_ns()}.txt").write_text(f"{stacks}\n{activities}\n{log}")


def nodes():
    raw = adb("exec-out", "uiautomator", "dump", "/dev/tty", check=False)
    match = re.search(r"<\?xml.*</hierarchy>", raw, re.S)
    return [node.attrib for node in ET.fromstring(match.group(0)).iter("node")] if match else []


def texts():
    return [node.get("text") for node in nodes() if node.get("text")]


def the_page_alone():
    screen = nodes()
    has_a_panel = any(n.get("resource-id") == f"{APP}:id/title" for n in screen)
    return not has_a_panel and any(n.get("text") == "out" for n in screen)


def by_id(name):
    return next((n for n in nodes() if n.get("resource-id") == f"{APP}:id/{name}"), None)


def picture(name):
    if SHOTS:
        shot = subprocess.run([ADB, "exec-out", "screencap", "-p"], capture_output=True, check=True, timeout=60)
        Path(SHOTS, f"{name}.png").write_bytes(shot.stdout)


def tap(node):
    left, top, right, bottom = map(int, re.findall(r"\d+", node.get("bounds")))
    adb("shell", "input", "tap", str((left + right) // 2), str((top + bottom) // 2))


def tap_words(*words):
    def found():
        wanted = [word.lower() for word in words]
        return next((n for n in nodes() if (n.get("text") or n.get("content-desc") or "").lower() in wanted), None)

    tap(until(found, " or ".join(words)))


def answer_the_dialog(button):
    tap(until(lambda: next((n for n in nodes() if n.get("resource-id", "").endswith(f":id/{button}")), None), button))


def app_on_top():
    shown = re.search(r"topResumedActivity.*", adb("shell", "dumpsys", "activity", "activities"))
    return shown.group(0) if shown else ""


def says(words):
    return until(lambda: any(words in text for text in texts()), words)


def version_of_the_app():
    return re.search(r"versionName=(\S+)", adb("shell", "dumpsys", "package", APP)).group(1)


def names_its_version():
    words = f"App {version_of_the_app()}"
    return until(lambda: (by_id("version") or {}).get("text") == words, words)


class FakeVega:
    def __init__(self, port=0, tls=None):
        self.asked = []
        self.took = {}
        self.status = 200
        self.leads_to = None
        self.waiting_leads_to = None
        self.cards = []
        self.news = threading.Condition()
        self.lines = 0
        self.hung_up = 0
        self.is_over = False
        self.answers = threading.Event()
        self.answers.set()
        fake = self

        class Handler(http.server.BaseHTTPRequestHandler):
            def do_GET(self):
                fake.asked.append(self.path)
                fake.answers.wait(PATIENCE)
                if self.path == "/waiting":
                    return self.tell_what_waits()
                self.send_response(302 if fake.leads_to else fake.status)
                if fake.leads_to:
                    self.send_header("Location", fake.leads_to)
                self.send_header("Content-Type", "text/html")
                self.end_headers()
                self.wfile.write(PAGE)

            def tell_what_waits(self):
                if fake.waiting_leads_to:
                    self.send_response(302)
                    self.send_header("Location", fake.waiting_leads_to)
                    return self.end_headers()
                self.send_response(200)
                self.send_header("Content-Type", "text/event-stream")
                self.end_headers()
                hung_up, told = fake.hung_up, None
                fake.lines += 1
                with contextlib.suppress(OSError):
                    while not fake.is_over and fake.hung_up == hung_up and not self.has_left():
                        if told is not fake.cards:
                            told = fake.cards
                            self.wfile.write(f"data: {json.dumps({'cards': told})}\n\n".encode())
                        with fake.news:
                            fake.news.wait(0.2)
                fake.lines -= 1

            def has_left(self):
                is_readable = select.select([self.connection], [], [], 0)[0]
                return bool(is_readable) and not self.connection.recv(1, socket.MSG_PEEK)

            def do_POST(self):
                fake.took[self.path] = self.rfile.read(int(self.headers["Content-Length"]))
                self.send_response(204)
                self.end_headers()

            def log_message(self, *_):
                pass

        self.server = http.server.ThreadingHTTPServer(("127.0.0.1", port), Handler)
        self.port = self.server.server_address[1]
        self.address = f"{'https' if tls else 'http'}://localhost:{self.port}"
        if tls:
            context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
            context.load_cert_chain(tls)
            self.server.socket = context.wrap_socket(self.server.socket, server_side=True)
        threading.Thread(target=self.server.serve_forever, daemon=True).start()
        adb("reverse", f"tcp:{self.port}", f"tcp:{self.port}")

    def tell(self, *cards):
        self.cards = [{"id": name, "who": who, "asks": asks} for name, who, asks in cards]
        with self.news:
            self.news.notify_all()

    def hang_up(self):
        self.hung_up += 1

    def calls(self):
        return self.asked.count("/waiting")

    def stop(self):
        self.is_over = True
        self.answers.set()
        self.server.shutdown()
        self.server.server_close()

    def shown(self):
        return [path for path in self.asked if path.startswith("/shown")]

    def loads(self):
        return self.asked.count("/")


class Phone(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        adb("install", "-r", str(APK))
        adb("shell", "settings", "put", "global", "window_animation_scale", "0")

    def setUp(self):
        self.forget_everything()
        adb("logcat", "-c")
        self.vega = FakeVega()
        self.addCleanup(self.vega.stop)

    def forget_everything(self):
        adb("shell", "am", "force-stop", APP)
        adb("shell", "run-as", APP, "rm", "-rf", "shared_prefs", "app_webview", "cache")
        adb("shell", "pm", "revoke", APP, NOTIFY)
        adb("shell", "pm", "clear-permission-flags", APP, NOTIFY, "user-set", "user-fixed")

    def tearDown(self):
        picture(self.id().rsplit(".", 1)[-1])

    def start(self):
        adb("shell", "am", "start", "-n", f"{APP}/.MainActivity")

    def type(self, address):
        tap(until(lambda: by_id("address"), "the field for the address"))

        def is_typed():
            adb("shell", "input", "keycombination", "113", "29")
            adb("shell", "input", "text", address)
            field = by_id("address")
            return field and field["text"] == address

        until(is_typed, f"{address} in the field")
        adb("shell", "input", "keyevent", "66")

    def start_with(self, address):
        kept = f"<map><string name='address'>{address}</string><boolean name='asked_to_notify' value='true' /></map>"
        adb("shell", f"run-as {APP} sh -c 'mkdir -p shared_prefs && cat > shared_prefs/MainActivity.xml'", typed=kept)
        self.start()

    def open_vega(self):
        self.start_with(self.vega.address)
        until(self.vega.shown, "the page")
        until(the_page_alone, "the page alone")


class App(Phone):
    def test_the_address_is_asked_once_and_remembered(self):
        self.start()
        self.type(self.vega.address)
        until(self.vega.shown, "the page")
        answer_the_dialog("permission_deny_button")
        until(the_page_alone, "the page after the question about notices")
        adb("shell", "am", "force-stop", APP)
        self.vega.asked.clear()
        self.start()
        until(self.vega.shown, "the page after a new start")
        until(the_page_alone, "the page alone")

    def test_an_address_without_https_is_refused(self):
        self.start()
        until(lambda: by_id("address"), "the field for the address")
        picture("first_start")
        self.type("http://vega.example.net")
        says("Please give an https address")
        self.assertIsNotNone(by_id("address"))

    def test_only_the_place_of_an_address_is_kept(self):
        self.start()
        self.type(f"{self.vega.address}/s/secret")
        until(self.vega.shown, "the page")
        self.assertFalse([path for path in self.vega.asked if "secret" in path])

    def test_a_computer_that_is_gone_is_named_and_tried_again(self):
        port = self.vega.port
        self.vega.stop()
        self.start_with(self.vega.address)
        says("cannot be reached")
        back = FakeVega(port)
        self.addCleanup(back.stop)
        tap(until(lambda: by_id("main"), "Try again"))
        until(back.shown, "the page once the computer is back")

    def test_a_proxy_without_vega_behind_it_is_told_apart(self):
        self.vega.status = 502
        self.start_with(self.vega.address)
        says("VEGA does not run")

    def test_something_that_is_not_vega_is_told_apart(self):
        self.vega.status = 404
        self.start_with(self.vega.address)
        says("not VEGA")

    def test_a_certificate_that_is_not_valid_is_refused(self):
        folder = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, folder)
        both = Path(folder, "both.pem")
        made = subprocess.run(
            ["openssl", "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "2",
             "-subj", "/CN=localhost", "-keyout", "-", "-out", "-"],
            capture_output=True, check=True)
        both.write_bytes(made.stdout)
        other = FakeVega(tls=both)
        self.addCleanup(other.stop)
        self.start_with(other.address)
        says("certificate")
        self.assertEqual(other.asked, [])

    def test_a_link_to_another_place_leaves_the_app(self):
        self.open_vega()
        link = until(lambda: next((n for n in nodes() if n.get("text") == "out"), None), "the link")
        tap(link)
        asked = re.compile(r"START .*android.intent.action.VIEW.*dat=http://localhost")
        until(lambda: asked.search(adb("logcat", "-d", "-s", "ActivityTaskManager")), "the link given to the phone")

    def test_an_address_that_leads_elsewhere_is_told_apart(self):
        self.vega.leads_to = "http://localhost:9/login"
        self.start_with(self.vega.address)
        says("not VEGA")

    def test_a_late_answer_does_not_take_the_address_away_while_it_is_typed(self):
        self.vega.status = 502
        self.vega.answers.clear()
        self.start_with(self.vega.address)
        says("Opening")
        until(lambda: self.vega.asked, "the request")
        tap(until(lambda: by_id("change"), "Change the address"))
        until(lambda: by_id("address"), "the field for the address")
        self.vega.answers.set()
        time.sleep(3)
        self.assertIsNotNone(until(nodes, "the screen") and by_id("address"))

    def test_the_page_before_is_covered_while_another_address_opens(self):
        self.open_vega()
        slow = FakeVega()
        self.addCleanup(slow.stop)
        slow.answers.clear()
        adb("shell", "input", "keyevent", "4")
        self.type(slow.address)
        says("Opening")
        height = int(re.findall(r"\d+", adb("shell", "wm", "size"))[1])
        adb("shell", "input", "tap", "5", str(height // 2))
        time.sleep(2)
        says("Opening")
        slow.answers.set()
        until(slow.shown, "the second page")
        until(the_page_alone, "the second page alone")

    def test_open_loads_the_page_again_and_the_way_back_does_not(self):
        self.open_vega()
        loads = self.vega.loads()
        adb("shell", "input", "keyevent", "4")
        tap(until(lambda: by_id("change"), "Back to VEGA"))
        until(the_page_alone, "the page as it was")
        self.assertEqual(self.vega.loads(), loads)
        adb("shell", "input", "keyevent", "4")
        tap(until(lambda: by_id("main"), "Open"))
        until(lambda: self.vega.loads() > loads, "the page loaded again")

    def test_files_of_the_phone_are_given_to_the_page(self):
        note = "/sdcard/Download/vega-note.txt"
        adb("shell", f"echo from the phone > {note}")
        adb("shell", "content", "call", "--uri", "content://media", "--method", "scan_file", "--arg", note)
        self.addCleanup(adb, "shell", "rm", "-f", note)
        self.open_vega()
        tap_words("add")
        says("Camera")
        picture("the_chooser")
        adb("shell", "input", "keyevent", "4")
        until(the_page_alone, "the page after nothing was chosen")
        self.assertEqual(self.vega.took, {})
        tap_words("add")
        tap_words("Files")
        tap_words("Show roots")
        tap_words("Downloads")
        tap_words("vega-note.txt")
        until(lambda: self.vega.took, "the file")
        self.assertEqual(self.vega.took, {"/took?vega-note.txt": b"from the phone\n"})
        until(the_page_alone, "the page as it was")

    def test_a_photo_is_taken_and_given_to_the_page(self):
        camera = "com.android.camera2"
        for permission in ("CAMERA", "RECORD_AUDIO", "ACCESS_FINE_LOCATION", "ACCESS_COARSE_LOCATION"):
            adb("shell", "pm", "grant", camera, f"android.permission.{permission}", check=False)
        self.open_vega()
        tap_words("add")
        tap_words("Camera")
        until(lambda: camera in app_on_top(), "the camera")

        def done():
            button = next((n for n in nodes() if n.get("resource-id", "").endswith("id/done_button")), None)
            if not button:
                adb("shell", "input", "keyevent", "27")
                time.sleep(3)
            return button

        tap(until(done, "the photo"))
        until(lambda: self.vega.took, "the photo in the page")
        [(name, photo)] = self.vega.took.items()
        self.assertRegex(name, r"^/took\?photo-\d+\.jpg$")
        self.assertTrue(photo.startswith(b"\xff\xd8\xff"))

    def test_a_key_does_not_reach_the_page_under_the_address(self):
        self.open_vega()

        def reaches_the_page():
            adb("shell", "input", "keyevent", "29")
            time.sleep(1)
            return "/key" in self.vega.asked

        until(reaches_the_page, "a key in the page")
        adb("shell", "input", "keyevent", "4")
        until(lambda: by_id("address"), "the address after Back")
        self.vega.asked.clear()
        self.assertFalse(reaches_the_page())

    def test_a_change_to_the_night_keeps_the_page(self):
        self.open_vega()
        loads = self.vega.loads()
        self.addCleanup(adb, "shell", "cmd", "uimode", "night", "no")
        adb("shell", "cmd", "uimode", "night", "yes")
        time.sleep(3)
        until(the_page_alone, "the page at night")
        self.assertEqual(self.vega.loads(), loads)

    def test_back_shows_the_address_and_then_leaves(self):
        self.open_vega()
        adb("shell", "input", "keyevent", "4")
        field = until(lambda: by_id("address"), "the address after Back")
        self.assertIn(str(self.vega.port), field.get("text"))
        for _ in range(2):
            adb("shell", "input", "keyevent", "4")
        until(lambda: (top := app_on_top()) and APP not in top, "the app left")

    def test_the_app_names_its_version_under_the_address_the_wait_and_a_trouble(self):
        self.start()
        until(lambda: by_id("address"), "the field for the address")
        names_its_version()
        self.vega.status = 502
        self.vega.answers.clear()
        self.type(self.vega.address)
        says("Opening")
        names_its_version()
        self.addCleanup(adb, "shell", "cmd", "uimode", "night", "no")
        adb("shell", "cmd", "uimode", "night", "yes")
        time.sleep(3)
        says("Opening")
        names_its_version()
        self.vega.answers.set()
        says("VEGA does not run")
        names_its_version()

    def test_the_page_learns_the_version_of_the_app_and_the_computer_does_not(self):
        self.open_vega()
        named = until(lambda: [path for path in self.vega.asked if path.startswith("/named")], "the app named to the page")
        self.assertEqual(named, [f"/named?app={version_of_the_app()}"])
        self.assertEqual(self.vega.loads(), 1)
        self.assertFalse([path for path in self.vega.asked if not path.startswith("/named") and "app=" in path])

    def test_the_page_stays_clear_of_the_bars(self):
        self.open_vega()
        width, height = map(int, re.findall(r"\d+", adb("shell", "wm", "size"))[:2])
        density = int(re.findall(r"\d+", adb("shell", "wm", "density"))[-1]) / 160
        page = int(self.vega.shown()[0].split("x")[1])
        self.assertLess(page, height / density - 20)


if __name__ == "__main__":
    unittest.main()
