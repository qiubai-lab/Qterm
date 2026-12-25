"""Collect isolated GPUI release window samples. Requires Python 3.10+ and psutil."""
import argparse
import json
import math
import os
from pathlib import Path
import statistics
import subprocess
import sys
import tempfile
import threading
import time

import psutil

from gpui_windows_metrics import GPU, ThreadActivity


ROOT = Path(__file__).resolve().parents[1]
BIN = "qterm-desktop.exe" if os.name == "nt" else "qterm-desktop"


def sample(parent, gpu, observed):
    tasks = [parent, *parent.children(recursive=True)]
    values = dict(rss=0, cpuSeconds=0, threads=0, contextSwitches=0, processes=0)
    ids = []
    for task in tasks:
        try:
            with task.oneshot():
                clocks = task.cpu_times()
                switches = task.num_ctx_switches()
                rss = task.memory_info().rss
                threads = task.num_threads()
        except psutil.NoSuchProcess:
            continue
        values["rss"] += rss
        values["cpuSeconds"] += clocks.user + clocks.system
        values["threads"] += threads
        values["contextSwitches"] += switches.voluntary + switches.involuntary
        values["processes"] += 1
        ids.append(task.pid)
        if task != parent:
            observed.add(task)
    values.update(gpu.sample(ids))
    return values


def run(binary, scene, thread_activity=False):
    events = []
    observed = set()
    shells = None
    gpu = GPU()
    threads = None
    try:
        with tempfile.TemporaryDirectory(prefix="qterm-bench-") as work:
            env = dict(os.environ, QTERM_SMOKE_SCENE=scene, TEMP=work, TMP=work, TMPDIR=work)
            if binary.stem.lower() == "qterm-legacy-bench":
                if scene == "stress":
                    raise ValueError("The historical harness supports idle and performance")
                env.update(QTERM_BENCH_TEMP=work, HOME=work, USERPROFILE=work,
                           WEBVIEW2_USER_DATA_FOLDER=str(Path(work) / "webview"))
            start = time.perf_counter()
            with subprocess.Popen([str(binary), "--smoke"], cwd=work, env=env, stdout=subprocess.PIPE,
                                  text=True, encoding="utf-8", errors="replace") as child:
                watchdog = threading.Timer(210, child.kill)
                watchdog.start()
                try:
                    proc = psutil.Process(child.pid)
                    if thread_activity:
                        threads = ThreadActivity(proc)
                    for line in child.stdout:
                        if not line.startswith("QTERM_METRIC "):
                            continue
                        now = time.perf_counter()
                        event = json.loads(line.split(" ", 1)[1])
                        if event.get("event") == "failed":
                            raise RuntimeError(event.get("description", "benchmark failed"))
                        event["atMs"] = round((now - start) * 1000, 3)
                        try:
                            event.update(sample(proc, gpu, observed))
                            if threads and event["event"] == "idle-start":
                                threads.start()
                            if threads and event["event"] == "idle-end":
                                event["switchesPerSecond"] = threads.finish()
                            if event["event"] in ("idle-start", "idle-end"):
                                identities = {child.pid for child in proc.children(recursive=True)
                                              if os.name != "nt" or child.name().lower() == "cmd.exe"}
                                if len(identities) < event["sessions"]:
                                    raise RuntimeError("idle sample missing expected child processes")
                                if event["event"] == "idle-start":
                                    shells = identities
                                elif shells != identities:
                                    raise RuntimeError("idle sample lost or replaced a shell")
                        except psutil.NoSuchProcess:
                            if event["event"].startswith("idle-"):
                                raise RuntimeError("idle sample lost the process tree") from None
                        events.append(event)
                    if child.wait():
                        raise RuntimeError(f"{scene} failed at event {len(events)}")
                except BaseException:
                    if child.poll() is None:
                        child.terminate()
                    raise
                finally:
                    watchdog.cancel()
                # WebView auxiliary processes can retain files in the isolated
                # profile briefly after the historical window exits.
                _, live = psutil.wait_procs(list(observed), timeout=5)
                if live:
                    # Preserve PID + birth time when diagnosing a timeout.
                    # Do not confuse a recycled Windows PID with the test shell.
                    matched = []
                    for task in live:
                        try:
                            if task.is_running():
                                matched.append((task.name(), task.pid, task.create_time()))
                        except psutil.NoSuchProcess:
                            pass
                    if matched:
                        raise RuntimeError(f"surviving descendants: {matched}")
        if not events or events[0]["event"] != "ready":
            raise RuntimeError("no window measurements returned")
        expected = {"idle": 5, "performance": 4, "stress": 11}[scene]
        if len(events) != expected:
            raise RuntimeError("incomplete measurement sequence")
        return events
    finally:
        gpu.close()
        if threads:
            threads.close()


def percentile(samples, p):
    return sorted(samples)[math.ceil(len(samples) * p) - 1]


def summary(rows):
    result = {"readyMs": statistics.median(run[0]["atMs"] for run in rows)}
    for index, row in enumerate(rows[0]):
        batch = [r[index] for r in rows]
        if row["event"] == "interactive":
            frames = [n for event in batch for n in event["paintIntervalsUs"]]
            keys = [n for event in batch for n in event["echoUs"]]
            result[f"visible{row['visible']}"] = {
                "echoP95Ms": percentile(keys, .95) / 1000,
                "paintP95Ms": percentile(frames, .95) / 1000,
                "over33msPct": round(100 * sum(n > 33400 for n in frames) / len(frames), 2),
            }
        if row["event"] == "idle-end":
            def delta(key):
                return statistics.median(r[index][key] - r[index-1][key] for r in rows)
            result[f"idle{row['sessions']}"] = {
                "treeRssMiB": round(statistics.median(ev["rss"] for ev in batch) / 2**20, 2),
                "cpuCorePct": round(100000 * delta("cpuSeconds") / delta("atMs"), 3),
                "contextSwitches": delta("contextSwitches"),
                "paints": statistics.median(ev["paints"] for ev in batch),
            }
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("scene", choices=["performance", "idle", "stress"])
    parser.add_argument("--exe", type=Path, default=ROOT / "desktop-gpui/target/release" / BIN)
    parser.add_argument("--runs", type=int, choices=range(1, 21), default=5)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--thread-activity", action="store_true",
                        help="Trace GPUI window and vsync switch rates in a separate Windows idle run")
    args = parser.parse_args()
    if args.thread_activity and (os.name != "nt" or args.scene != "idle"
                                 or args.exe.stem.lower() != "qterm-desktop"):
        parser.error("--thread-activity needs the Windows GPUI idle scene")
    rows = []
    for i in range(args.runs + 1):
        print(f"{args.scene} {i}/{args.runs}" if i else "Warm-up", flush=True)
        data = run(args.exe.resolve(), args.scene, args.thread_activity)
        if i:
            rows.append(data)
            result = dict(scene=args.scene, platform=sys.platform, runs=rows, summary=summary(rows))
            args.output.write_text(json.dumps(result, separators=(",", ":")) + "\n", encoding="utf-8")
            print(result["summary"], flush=True)


if __name__ == "__main__":
    main()
