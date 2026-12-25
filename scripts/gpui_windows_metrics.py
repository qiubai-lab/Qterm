"""Optional Windows diagnostics, scoped to the benchmark's own process tree."""
import ctypes as ct
from ctypes import wintypes as win
import os
import time


class Value(ct.Structure):
    _fields_ = [("status", ct.c_uint32), ("number", ct.c_double)]


class Item(ct.Structure):
    _fields_ = [("instance", ct.c_wchar_p), ("value", Value)]


class Raw(ct.Structure):
    _fields_ = [("status", win.DWORD), ("time", win.FILETIME),
                ("number", ct.c_longlong), ("base", ct.c_longlong), ("count", win.DWORD)]


class RawItem(ct.Structure):
    _fields_ = [("instance", ct.c_wchar_p), ("value", Raw)]


class Counters:
    def __init__(self, paths):
        self.query = ct.c_void_p()
        self.handles = {}
        if os.name != "nt":
            return
        self.pdh = ct.windll.pdh
        if self.pdh.PdhOpenQueryW(None, 0, ct.byref(self.query)):
            return
        for key, path in paths.items():
            handle = ct.c_void_p()
            if not self.pdh.PdhAddEnglishCounterW(self.query, path, 0, ct.byref(handle)):
                self.handles[key] = handle

    def collect(self):
        return self.handles and self.pdh.PdhCollectQueryData(self.query) == 0

    def values(self, key, prefixes, raw_value=False):
        handle = self.handles.get(key)
        if not handle:
            return
        size, count = ct.c_uint32(), ct.c_uint32()
        args = handle, 0x200, ct.byref(size), ct.byref(count)
        if raw_value:
            read, item = self.pdh.PdhGetRawCounterArrayW, RawItem
            args = handle, ct.byref(size), ct.byref(count)
        else:
            read, item = self.pdh.PdhGetFormattedCounterArrayW, Item
        read(*args, None)
        if size.value == 0 or size.value > 8 * 1024 * 1024:
            return
        raw = ct.create_string_buffer(size.value)
        if read(*args, raw):
            return
        if count.value * ct.sizeof(item) > len(raw):
            return
        items = ct.cast(raw, ct.POINTER(item))
        for i in range(count.value):
            name = items[i].instance or ""
            if name.startswith(prefixes) and items[i].value.status in (0, 1):
                yield name, items[i].value.number

    def close(self):
        if self.query:
            self.pdh.PdhCloseQuery(self.query)


class GPU(Counters):
    def __init__(self):
        super().__init__({
            "dedicatedBytes": r"\GPU Process Memory(*)\Dedicated Usage",
            "sharedBytes": r"\GPU Process Memory(*)\Shared Usage",
            "enginePctSum": r"\GPU Engine(*)\Utilization Percentage",
        })

    def sample(self, pids):
        if not self.collect():
            return {}
        prefixes = tuple(f"pid_{pid}_" for pid in pids)
        result = {}
        for label in self.handles:
            values = [value for _, value in self.values(label, prefixes)]
            if values:
                result[label] = round(sum(values), 3)
        return result


def window_threads(pid):
    threads = set()
    ui = ct.windll.user32
    ui.GetWindowThreadProcessId.argtypes = [win.HWND, ct.POINTER(win.DWORD)]
    ui.IsWindowVisible.argtypes = [win.HWND]

    @ct.WINFUNCTYPE(win.BOOL, win.HWND, win.LPARAM)
    def visit(window, _):
        owner = win.DWORD()
        thread = ui.GetWindowThreadProcessId(window, ct.byref(owner))
        if owner.value == pid and ui.IsWindowVisible(window):
            threads.add(thread)
        return True

    ui.EnumWindows(visit, 0)
    return threads


def is_vsync(thread_id):
    kernel = ct.windll.kernel32
    kernel.OpenThread.restype = win.HANDLE
    kernel.GetThreadDescription.argtypes = [win.HANDLE, ct.POINTER(ct.c_void_p)]
    handle = win.HANDLE(kernel.OpenThread(0x0800, False, thread_id))  # query limited information
    if not handle:
        return False
    text = ct.c_void_p()
    try:
        code = kernel.GetThreadDescription(handle, ct.byref(text))
        return code >= 0 and bool(text.value) and ct.wstring_at(text.value) == "VSyncProvider"
    finally:
        if text.value:
            kernel.LocalFree(text)
        kernel.CloseHandle(handle)


class ThreadActivity(Counters):
    """Group counters from the desktop threads observed at both ends of the interval."""
    def __init__(self, process):
        name = os.path.splitext(process.name())[0]
        super().__init__({key: rf"\Thread({name}/*)\{key}" for key in
                          ("ID Thread", "ID Process", "Context Switches/sec")})
        self.prefixes = (name + "/", name + "#")
        self.process = process
        self.started = {}
        self.before = {}
        self.at = 0

    def snapshot(self):
        # PDH can renumber instances as threads come and go. Map the raw
        # cumulative values to TIDs separately for each observation.
        if not self.collect():
            raise RuntimeError("Windows thread counters unavailable")
        pids = dict(self.values("ID Process", self.prefixes, True))
        ids = dict(self.values("ID Thread", self.prefixes, True))
        return {ids[n]: v for n, v in self.values("Context Switches/sec", self.prefixes, True)
                if pids.get(n) == self.process.pid and n in ids}

    def start(self):
        ui = window_threads(self.process.pid)
        self.started = {}
        for thread in self.process.threads():
            self.started[thread.id] = ("window" if thread.id in ui else
                                       "vsync" if is_vsync(thread.id) else "other")
        self.before = self.snapshot()
        self.at = time.perf_counter()

    def finish(self):
        after = self.snapshot()
        duration = time.perf_counter() - self.at
        rates = {}
        for tid, label in self.started.items():
            if tid not in self.before or tid not in after:
                continue
            delta = after[tid] - self.before[tid]
            if delta >= 0:
                rates[label] = rates.get(label, 0) + delta / duration
        if "window" not in rates or "vsync" not in rates:
            raise RuntimeError("The GPUI window and VSyncProvider threads must both be sampled")
        return {k: round(v, 2) for k, v in rates.items()}
