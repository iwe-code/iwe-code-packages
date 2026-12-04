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
        self.css_custom_data = None
        self.sequence = 0
        self.diagnostics = {}
        self.versions = {}
        self.project_ready = False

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
                    if msg["error"].get("code") == -32801:
                        raise BlockingIOError(msg["error"].get("message"))
                    raise RuntimeError(msg["error"].get("message"))
                return msg.get("result")
        raise TimeoutError(method)

    def notification(self, msg):
        if msg["method"] == "experimental/serverStatus":
            self.project_ready = msg["params"].get("quiescent") is True
        if msg["method"] == "textDocument/publishDiagnostics":
            params = msg["params"]
            self.diagnostics[file_path(params["uri"])] = params
        if "id" in msg:
            result = None
            if msg["method"] == "fs/content" and msg["params"].get("uri") == "qiwe-css://profile/custom-data.json":
                result = self.css_custom_data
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

    def wait_for_rust_project(self, timeout=60):
        deadline = time.monotonic() + timeout
        while not self.project_ready:
            remaining = deadline - time.monotonic()
            if remaining <= 0:
                raise TimeoutError("rust-analyzer did not finish loading the Cargo workspace")
            try:
                msg = self.messages.get(timeout=remaining)
            except queue.Empty as error:
                raise TimeoutError("rust-analyzer did not report a ready Cargo workspace") from error
            if msg is None:
                raise RuntimeError("rust-analyzer exited while loading the Cargo workspace")
            if "method" in msg:
                self.notification(msg)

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
    synchronization = capabilities.get("textDocumentSync", 0)
    if isinstance(synchronization, dict):
        synchronization = synchronization.get("change")
    changes = [(doc, changed, True)]
    if scenario.get("recover"):
        changes.append((changed, doc, False))
    for previous, replacement, expect_error in changes:
        path = file_path(uri)
        client.diagnostics.pop(path, None)
        version = client.versions.get(uri, 1) + 1
        client.versions[uri] = version
        edit = {"text": replacement}
        if synchronization == 2:
            edit["range"] = {
                "start": {"line": 0, "character": 0},
                "end": {
                    "line": previous.count("\n"),
                    "character": len(previous.split("\n")[-1].encode("utf-16-le")) // 2,
                },
            }
        client.send({
            "method": METHOD + "didChange",
            "params": {"textDocument": {"uri": uri, "version": version}, "contentChanges": [edit]},
        })
        deadline = time.monotonic() + 22
        messages = []
        while time.monotonic() < deadline:
            if capabilities.get("diagnosticProvider"):
                result = client.request(METHOD + "diagnostic", {"textDocument": {"uri": uri}})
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
                publication = client.diagnostics.get(path)
                if publication is None or publication.get("version") not in (None, version):
                    continue
                reports = publication.get("diagnostics", [])
            messages = [item.get("message", "") for item in reports]
            if any(needle in message.lower() for message in messages) == expect_error:
                print("PASS", scenario["project"], "unsaved diagnostic" if expect_error else "diagnostic cleared",
                      scenario["message"], flush=True)
                break
            if capabilities.get("diagnosticProvider"):
                time.sleep(0.2)
        else:
            print("FAIL", scenario["project"], "diagnostic" if expect_error else "diagnostic recovery",
                  scenario["message"], messages[:6], flush=True)
            return False
    return True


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


def check(project, provider, scenarios, args, log, bundled=False, program=None):
    base = (args.projects / project).resolve()
    descriptor = ROOT / "packages" / provider / "language.json"
    routes = json.loads(descriptor.read_text())["routes"]
    selected = next(r for r in routes if not r["server"].get("program")) if bundled else routes[0]
    if program:
        selected = next(r for r in routes if r["server"].get("program") == program)
    route = substitute(selected, base)
    server = route["server"]
    settings = dict(server.get("settings", {}))
    if server.get("program") == "vscode-css-language-server":
        for section in ("css", "scss", "less"):
            settings.setdefault(section, {})
    client = Client(server_command(server, args.adapter), base, settings, log)
    initialization = dict(server.get("initializationOptions", {}))
    if server.get("program") == "typescript-language-server":
        # Match the editor's semantic server while the project loads.
        initialization.setdefault("tsserver", {}).setdefault("useSyntaxServer", "never")
    extensions = initialization.pop("qiweCssCustomData", {})
    if extensions and (base / "package.json").is_file():
        manifest = json.loads((base / "package.json").read_text(encoding="utf8"))
        directives = [
            directive for package, data in extensions.items()
            if any(package in manifest.get(section, {}) for section in
                   ("dependencies", "devDependencies", "peerDependencies", "optionalDependencies"))
            for directive in data.get("atDirectives", [])
        ]
        if directives:
            client.css_custom_data = json.dumps({"version": 1.1, "atDirectives": directives})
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
                    "experimental": {"serverStatusNotification": True},
                    "workspace": {"configuration": True, "workspaceFolders": True},
                    "textDocument": {
                        "completion": {"completionItem": {"snippetSupport": False}},
                        "definition": {"linkSupport": True},
                        "publishDiagnostics": {"versionSupport": True},
                        "diagnostic": {"relatedDocumentSupport": False},
                    },
                },
                "initializationOptions": initialization,
            },
        )
        client.send({"method": "initialized", "params": {}})
        if getattr(client, "css_custom_data", None):
            client.send({"method": "css/customDataChanged", "params": [["qiwe-css://profile/custom-data.json"]]})
        capabilities = initialized.get("capabilities", {})
        for scenario in scenarios:
            source = base / scenario["file"]
            uri = source.as_uri()
            doc = source.read_text()
            if uri not in opened:
                opened.add(uri)
                language = next(
                        language for suffix, language in sorted(
                            route["languages"].items(), key=lambda item: -len(item[0])
                        )
                        if source.name.lower().endswith("." + suffix)
                    )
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
            if (initialized.get("serverInfo") or {}).get("name") == "rust-analyzer":
                client.wait_for_rust_project()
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
            expected = scenario.get("target") or scenario.get("label") or scenario.get("documentation")
            got = []
            for _ in range(6):
                params = {"textDocument": {"uri": uri}, "position": position}
                if method == "references":
                    params["context"] = {"includeDeclaration": False}
                try:
                    result = client.request(METHOD + method, params)
                except BlockingIOError:
                    # Keep the session while rust-analyzer refreshes its workspace index.
                    time.sleep(0.5)
                    continue
                if scenario.get("documentLink") and not result:
                    links = client.request(METHOD + "documentLink", {"textDocument": {"uri": uri}})
                    caret = (position["line"], position["character"])
                    result = [
                        {"uri": link["target"]} for link in links or []
                        if (link["range"]["start"]["line"], link["range"]["start"]["character"]) <= caret
                        < (link["range"]["end"]["line"], link["range"]["end"]["character"])
                        and link.get("target", "").startswith("file:")
                    ]
                if method == "hover":
                    contents = (result or {}).get("contents", [])
                    blocks = contents if isinstance(contents, list) else [contents]
                    got = [block if isinstance(block, str) else block.get("value", "") for block in blocks]
                elif method == "completion":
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
                        if "targetLine" not in scenario
                        or (i.get("targetSelectionRange") or i.get("range") or {}).get("start", {}).get("line") == scenario["targetLine"]
                    ]
                    got = [
                        p.relative_to(base).as_posix()
                        if p.is_relative_to(base)
                        else p.as_posix()
                        for p in paths
                    ]
                expected_path = (base / expected).resolve() if method != "completion" and "*" not in expected else None
                if any(
                    value == expected
                    or (method == "hover" and expected in value)
                    or (expected_path is not None and (base / value).resolve() == expected_path)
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
        if log and (not ok or sys.exc_info()[0] is not None):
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
    parser.add_argument("--native-only", action="store_true", help="Run only bundled Rust adapter scenarios")
    parser.add_argument("only", nargs="*")
    args = parser.parse_args()
    args.adapter = args.adapter.resolve()
    scenarios = json.loads((ROOT / "tests/scenarios.json").read_text()) + json.loads(
        (ROOT / "tests/analysis.json").read_text()
    )
    failed = []
    for project in args.only or list(dict.fromkeys(s["project"] for s in scenarios)):
        try:
            groups = {}
            for case in scenarios:
                if case["project"] == project:
                    if case.get("editorOnly"):
                        print("EDITOR", project, case["method"], case.get("marker", ""), flush=True)
                        continue
                    provider = case.get("provider", "typescript" if project == "react" else project)
                    bundled = case.get("bundledAdapter", False)
                    if args.native_only and not bundled:
                        descriptor = ROOT / "packages" / provider / "language.json"
                        if json.loads(descriptor.read_text())["routes"][0]["server"].get("program"):
                            continue
                    groups.setdefault((provider, bundled, case.get("serverProgram")), []).append(case)
            results = []
            for (provider, bundled, program), cases in groups.items():
                with tempfile.TemporaryFile() as log:
                    results.append(check(project, provider, cases, args, log, bundled, program))
            if groups and all(results):
                continue
        except (KeyError, OSError, ValueError, RuntimeError, queue.Empty) as exc:
            print(project, type(exc).__name__, str(exc), file=sys.stderr, flush=True)
        failed.append(project)
    sys.exit(bool(failed))
