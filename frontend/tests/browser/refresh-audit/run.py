"""Exercise mounted routes against a disposable local receiver and synthetic publisher."""
import argparse
from contextlib import ExitStack
import json
import os
from pathlib import Path
import secrets
import socket
import signal
import subprocess
import tempfile
import time
import urllib.request

here = Path(__file__).resolve().parent
parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("--repo", type=Path, default=here.parents[3], help="Checkout containing frontend/ and plugin/")
parser.add_argument("--publisher-repo", type=Path, help="Checkout containing the release plugin/ when built separately from the frontend")
source = parser.add_mutually_exclusive_group(required=True)
source.add_argument("--api", type=Path, help="Built sroster-api binary")
source.add_argument("--image", help="Locally built API image in Podman")
parser.add_argument("--preferences", action="store_true", help="Save settings on desktop and reopen them in separate owner and friend sessions on phone")
parser.add_argument("--editor-locale", choices=["en", "tr", "de", "es", "pt-BR"],
                    help="Measure both customization panels using the fixture owner's saved language")
parser.add_argument("--stable-inventory", action="store_true", help="Hold stack quantities constant for comparison")
parser.add_argument("--generations", type=int, default=1, help="Observe multiple complete publisher updates per route")
parser.add_argument("--chromium", default="chromium")
parser.add_argument("--port", type=int, default=18592)
devices_by_theme = {"desktop": "light", "desktop-dark": "dark", "compact-light": "light",
                    "compact": "dark", "phone-light": "light", "phone": "dark"}
parser.add_argument("--devices", nargs="+", choices=devices_by_theme,
                    default=["desktop","compact","phone"], help="Choose desktop rail states, phone and themes")
parser.add_argument("--match", action="append", default=[], help="Match a path substring or use editor=summary or editor=console")
parser.add_argument("--results", required=True, type=Path)
args = parser.parse_args()
if args.generations < 1:
    parser.error("--generations must be positive")
if args.editor_locale:
    if args.preferences or args.match:
        parser.error("--editor-locale selects the two editor cases itself")
    args.match = ["editor=summary", "editor=console"]
repo = args.repo.resolve()
publisher_repo = (args.publisher_repo or repo).resolve()
web = f"http://127.0.0.1:{args.port}"
api = f"http://127.0.0.1:{args.port+1}"


def wait_url(url, process):
    for _ in range(600):
        if process.poll() is not None:
            raise RuntimeError(f"Service exited with status {process.returncode}")
        try:
            with urllib.request.urlopen(url, timeout=1) as response:
                if response.status == 200:
                    return
        except OSError:
            time.sleep(0.1)
    raise TimeoutError(f"Waiting for {url}")


def stop(process):
    if process.poll() is None:
        process.terminate()
        try:
            process.wait(timeout=5)
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait()


def interrupted(signum, frame):
    raise KeyboardInterrupt()


signal.signal(signal.SIGTERM, interrupted)
with tempfile.TemporaryDirectory(prefix="sroster-refresh-") as name, ExitStack() as stack:
    for port in (args.port, args.port + 1):
        with socket.socket() as available:
            available.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
            available.bind(("127.0.0.1", port))
    directory = Path(name)
    database = directory / "fixture.sqlite3"
    env = {**os.environ, "AUDIT_SESSION": secrets.token_urlsafe(32), "AUDIT_GENERATIONS": str(args.generations),
           "AUDIT_STABLE_INVENTORY": str(int(args.stable_inventory))}
    if args.preferences:
        env.update(AUDIT_READER=secrets.token_urlsafe(32), AUDIT_FRIEND=secrets.token_urlsafe(32))
    if args.editor_locale:
        env["AUDIT_EDITOR_LOCALE"] = args.editor_locale
    # Exclude configured live destinations (webhooks, OIDC, game data, etc.) from the test receiver.
    service_env = {key: value for key, value in os.environ.items() if not key.startswith("SROSTER_")}
    settings = {"SROSTER_ORIGIN": web, "SROSTER_BIND": f"127.0.0.1:{args.port+1}",
                "SROSTER_DB": str(database), "SROSTER_FEEDBACK_REVIEWERS": "fixture-owner"}
    if args.api:
        command = [args.api.resolve()]
        service_env.update(settings)
    else:
        settings.update(SROSTER_DB="/fixture/fixture.sqlite3", SROSTER_BIND="0.0.0.0:8001")
        container = "sroster-refresh-" + secrets.token_hex(6)
        command = ["podman", "run", "--name", container, "--rm", "--pull=never", "--userns=keep-id",
                   "--user", f"{os.getuid()}:{os.getgid()}", "-p", f"127.0.0.1:{args.port+1}:8001",
                   "-v", f"{directory}:/fixture:Z"]
        for key, value in settings.items():
            command.extend(["-e", f"{key}={value}"])
        command.append(args.image)
    def start(command, **options):
        process = subprocess.Popen(command, **options)
        stack.callback(stop, process)
        return process
    receiver = start(command, env=service_env)
    if args.image:
        stack.callback(subprocess.run, ["podman", "stop", "--time", "1", container],
                       stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, check=False)
    wait_url(api + "/healthz", receiver)
    publisher = start(["python3", here/"fixture.py", publisher_repo, database, api], env=env,
                      stdout=subprocess.PIPE, text=True)
    if publisher.stdout.readline().strip() != "Fixture ready":
        raise RuntimeError("Synthetic publisher could not initialize")
    preview = start(["node", here/"serve.mjs", repo/"frontend", directory, str(args.port),
                     str(args.port+1), *args.match], env=env)
    wait_url(web + "/__audit/cases", preview)
    devices = ("writer", "reader", "friend") if args.preferences else tuple(dict.fromkeys(args.devices))
    browsers = []
    for device in devices:
        command = [args.chromium, "--headless", "--disable-background-networking", "--no-first-run",
                   "--disable-background-timer-throttling", "--disable-renderer-backgrounding",
                   f"--user-data-dir={directory/device}", "--window-size=1500,1000",
                   "--enable-unsafe-swiftshader", "--use-angle=swiftshader"]
        if devices_by_theme.get(device, "dark" if device == "reader" else "light") == "dark":
            command.append("--force-dark-mode")
        command.append(f"{web}/__audit/preferences/{device}" if args.preferences else f"{web}/__audit?device={device}")
        browser = start(command, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        browsers.append(browser)
        if args.preferences:
            deadline = time.monotonic() + 90
            while not (directory / (device + ".json")).exists():
                if time.monotonic() > deadline or any(p.poll() is not None for p in (browser, receiver, preview, publisher)):
                    raise RuntimeError(f"Preference check stopped or timed out in {device}")
                time.sleep(0.2)
    deadline = time.monotonic() + 900
    while not all((directory/(device+".json")).exists() for device in devices):
        if time.monotonic() > deadline or any(p.poll() is not None for p in [*browsers,preview,receiver,publisher]):
            raise RuntimeError("An audit worker stopped or timed out")
        time.sleep(0.5)
    results = {device:json.loads((directory/(device+".json")).read_text()) for device in devices}
    args.results.write_text(json.dumps(results, indent=2))
    failures = []
    for device, rows in results.items():
        print(f"{device}: {len(rows)} cases, {sum(row.get('failedReads',0) for row in rows)} injected HTTP failures")
        for row in rows:
            if row["errors"]:
                failures.append((device,row["path"],row["errors"]))
    for failure in failures:
        print(*failure)
    raise SystemExit(1 if failures else 0)
