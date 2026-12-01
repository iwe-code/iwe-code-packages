"""Check published profile settings against installed language servers."""

import argparse
import fnmatch
import json
import os
import queue
import shutil
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path, PurePosixPath, PureWindowsPath
from urllib.parse import unquote, urlsplit

ROOT = Path(__file__).resolve().parents[1]
METHOD = "textDocument/"


def file_path(uri, windows=os.name == "nt"):
    parsed = urlsplit(uri)
    if parsed.scheme != "file":
        raise ValueError(f"Expected a file URI: {uri}")
    path = unquote(parsed.path)
    if parsed.netloc and parsed.netloc.lower() != "localhost":
        path = f"//{parsed.netloc}/{path.lstrip('/')}"
    elif windows and path.startswith("/") and PureWindowsPath(path[1:]).drive:
        path = path[1:]
    return PureWindowsPath(path) if windows else PurePosixPath(path)


class Client:
    def __init__(self, command, cwd, settings, log):
        self.log = log
        self.process = subprocess.Popen(
            command,
            cwd=cwd,
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=self.log,
        )
        self.settings = settings
        self.root = cwd
        self.messages = queue.Queue()
        threading.Thread(target=self.receive, daemon=True).start()
        self.sequence = 0
        self.diagnostics = {}

    def receive(self):
        stream = self.process.stdout
        try:
            while True:
                length = None
                while True:
                    line = stream.readline()
                    if not line:
                        return
                    if line in (b"\r\n", b"\n"):
                        break
                    key, value = line.partition(b":")[::2]
                    if key.lower() == b"content-length":
                        length = int(value.strip())
                self.messages.put(json.loads(stream.read(length)))
        finally:
            self.messages.put(None)

    def send(self, data):
        body = json.dumps(dict(jsonrpc="2.0", **data)).encode()
        self.process.stdin.write(f"Content-Length: {len(body)}\r\n\r\n".encode() + body)
        self.process.stdin.flush()

    def request(self, method, params):
        self.sequence += 1
        self.send({"id": self.sequence, "method": method, "params": params})
        deadline = time.monotonic() + 35
        while time.monotonic() < deadline:
            msg = self.messages.get(timeout=max(0.01, deadline - time.monotonic()))
            if msg is None:
                raise RuntimeError("Language server exited")
            if "method" in msg:
                self.notification(msg)
            elif msg.get("id") == self.sequence:
                if "error" in msg:
                    raise RuntimeError(msg["error"].get("message"))
                return msg.get("result")
        raise TimeoutError(method)

    def notification(self, msg):
        if msg["method"] == "textDocument/publishDiagnostics":
            params = msg["params"]
            self.diagnostics[file_path(params["uri"])] = params
        if "id" in msg:
            result = None
            if msg["method"] == "workspace/configuration":
                result = []
                for item in msg["params"]["items"]:
                    section = self.settings
                    for key in item.get("section", "").split("."):
                        if key:
                            section = (section or {}).get(key)
                    result.append(section)
            if msg["method"] == "workspace/workspaceFolders":
                result = [{"uri": self.root.as_uri(), "name": self.root.name}]
            self.send({"id": msg["id"], "result": result})

    def stop(self):
        self.process.terminate()
        try:
            self.process.wait(timeout=5)
        except subprocess.TimeoutExpired:
            self.process.kill()
            self.process.wait()
        self.log.seek(0)
        log = self.log.read()[-1600:].decode(errors="replace")
        self.log.close()
        return log


def substitute(value, root):
    if isinstance(value, str):
        return (
            value.replace("\u0024{root}", str(root))
            .replace("\u0024{typescriptSdk}", str(root / "node_modules/typescript/lib"))
            .replace(
                "\u0024{pythonInterpreter}",
                str(
                    root
                    / ".venv"
                    / ("Scripts/python.exe" if os.name == "nt" else "bin/python")
                ),
            )
        )
    if isinstance(value, dict):
        return {k: substitute(v, root) for k, v in value.items()}
    if isinstance(value, list):
        return [substitute(v, root) for v in value]
    return value


def check_diagnostics(client, uri, doc, scenario, capabilities):
    needle = scenario["message"].lower()
    changed = doc.replace(scenario["replace"], scenario["with"], 1)
    if changed == doc:
        raise ValueError("Invalid diagnostic fixture")
    client.diagnostics.pop(file_path(uri), None)
    edit = {"text": changed}
    synchronization = capabilities.get("textDocumentSync", 0)
    if isinstance(synchronization, dict):
        synchronization = synchronization.get("change")
    if synchronization == 2:
        edit["range"] = {
            "start": {"line": 0, "character": 0},
            "end": {
                "line": doc.count("\n"),
                "character": len(doc.split("\n")[-1].encode("utf-16-le")) // 2,
            },
        }
    client.send(
        {
            "method": METHOD + "didChange",
            "params": {
                "textDocument": {"uri": uri, "version": 2},
                "contentChanges": [edit],
            },
        }
    )
    messages = []
    reported_uri = uri
    deadline = time.monotonic() + 22
    while time.monotonic() < deadline:
        if capabilities.get("diagnosticProvider"):
            result = client.request(
                METHOD + "diagnostic", {"textDocument": {"uri": uri}}
            )
            reports = (result or {}).get("items", [])
        else:
            try:
                event = client.messages.get(timeout=0.5)
                if event is None:
                    raise RuntimeError("Server exited")
                if "method" in event:
                    client.notification(event)
            except queue.Empty:
                pass
            publication = client.diagnostics.get(file_path(uri), {})
            reported_uri = publication.get("uri", uri)
            reports = publication.get("diagnostics", [])
        messages = [item.get("message", "") for item in reports]
        if any(needle in msg.lower() for msg in messages):
            if reported_uri != uri:
                print("Diagnostic URI", scenario["project"], uri, "->", reported_uri)
            print(
                "PASS",
                scenario["project"],
                "unsaved diagnostic",
                scenario["message"],
                flush=True,
            )
            return True
        if capabilities.get("diagnosticProvider"):
            time.sleep(0.2)
    print(
        "FAIL",
        scenario["project"],
        "unsaved diagnostic",
        scenario["message"],
        messages[:6],
        flush=True,
    )
    return False


def server_command(server, adapter):
    executable = server.get("program")
    if not executable:
        if os.name == "nt" and not adapter.suffix:
            adapter = adapter.with_suffix(".exe")
        return [str(adapter), *server["args"]]
    program = shutil.which(executable)
    if not program:
        raise ValueError(f"Missing {executable}")
    wrapper = Path(program)
    if (
        os.name == "nt"
        and wrapper.suffix.lower() in {".cmd", ".bat"}
        and server.get("npmPackage")
    ):
        package = wrapper.parent.parent / server["npmPackage"]
        entry = json.loads((package / "package.json").read_text(encoding="utf8"))["bin"]
        if isinstance(entry, dict):
            entry = entry[executable]
        return ["node", str(package / entry), *server["args"]]
    return [program, *server["args"]]


def check(project, scenarios, args, log):
    base = (args.projects / project).resolve()
    descriptor = (
        ROOT
        / "packages"
        / ("typescript" if project == "react" else project)
        / "language.json"
    )
    route = substitute(json.loads(descriptor.read_text())["routes"][0], base)
    server = route["server"]
    client = Client(
        server_command(server, args.adapter), base, server.get("settings", {}), log
    )
    opened = set()
    ok = True
    try:
        initialized = client.request(
            "initialize",
            {
                "processId": os.getpid(),
                "rootUri": base.as_uri(),
                "rootPath": str(base),
                "workspaceFolders": [{"uri": base.as_uri(), "name": project}],
                "capabilities": {
                    "workspace": {"configuration": True, "workspaceFolders": True},
                    "textDocument": {
                        "completion": {"completionItem": {"snippetSupport": False}},
                        "definition": {"linkSupport": True},
                        "publishDiagnostics": {"versionSupport": True},
                    },
                },
                "initializationOptions": server.get("initializationOptions", {}),
            },
        )
        client.send({"method": "initialized", "params": {}})
        capabilities = initialized.get("capabilities", {})
        for scenario in scenarios:
            source = base / scenario["file"]
            uri = source.as_uri()
            doc = source.read_text()
            if uri not in opened:
                opened.add(uri)
                language = route["languages"][source.suffix[1:]]
                client.send(
                    {
                        "method": METHOD + "didOpen",
                        "params": {
                            "textDocument": {
                                "uri": uri,
                                "languageId": language,
                                "text": doc,
                                "version": 1,
                            }
                        },
                    }
                )
            if scenario["method"] == "diagnostic":
                if not check_diagnostics(client, uri, doc, scenario, capabilities):
                    ok = False
                continue
            offset = doc.index(scenario["marker"]) + scenario["offset"]
            before = doc[:offset]
            position = {
                "line": before.count("\n"),
                "character": len(before.split("\n")[-1].encode("utf-16-le")) // 2,
            }
            method = scenario["method"]
            expected = scenario.get("target") or scenario.get("label")
            got = []
            for _ in range(6):
                params = {"textDocument": {"uri": uri}, "position": position}
                if method == "references":
                    params["context"] = {"includeDeclaration": False}
                result = client.request(METHOD + method, params)
                if method == "completion":
                    items = (
                        (result or [])
                        if isinstance(result, list)
                        else (result or {}).get("items", [])
                    )
                    got = [i.get("label", "") for i in items]
                else:
                    items = (
                        result
                        if isinstance(result, list)
                        else [result]
                        if result
                        else []
                    )
                    paths = [
                        Path(file_path(i.get("uri") or i.get("targetUri"))).resolve()
                        for i in items
                    ]
                    got = [
                        p.relative_to(base).as_posix()
                        if p.is_relative_to(base)
                        else p.as_posix()
                        for p in paths
                    ]
                if any(
                    value == expected
                    or ("*" in expected and fnmatch.fnmatch(value, expected))
                    for value in got
                ):
                    break
                time.sleep(0.5)
            else:
                print(
                    "FAIL",
                    project,
                    scenario["file"],
                    scenario["marker"],
                    "wanted",
                    expected,
                    "received",
                    [v for v in got if "display" in v.lower()] or got[:20],
                    flush=True,
                )
                ok = False
                continue
            print("PASS", project, method, scenario["marker"], expected, flush=True)
    finally:
        log = client.stop()
        if not ok and log:
            print(log, file=sys.stderr)
    return ok


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("projects", type=Path)
    parser.add_argument(
        "--adapter",
        type=Path,
        default=(ROOT / "target/release/iwe-framework-navigation"),
    )
    parser.add_argument("only", nargs="*")
    args = parser.parse_args()
    scenarios = json.loads((ROOT / "tests/scenarios.json").read_text()) + json.loads(
        (ROOT / "tests/analysis.json").read_text()
    )
    failed = []
    for project in args.only or list(dict.fromkeys(s["project"] for s in scenarios)):
        try:
            with tempfile.TemporaryFile() as log:
                if check(
                    project,
                    [s for s in scenarios if s["project"] == project],
                    args,
                    log,
                ):
                    continue
        except (KeyError, OSError, ValueError, RuntimeError, queue.Empty) as exc:
            print(project, type(exc).__name__, str(exc), file=sys.stderr, flush=True)
        failed.append(project)
    sys.exit(bool(failed))
