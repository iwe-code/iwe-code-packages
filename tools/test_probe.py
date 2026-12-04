import queue
import unittest
from pathlib import PurePosixPath, PureWindowsPath

from probe import Client, file_path


class FileUriTests(unittest.TestCase):
    def test_windows_server_uri_matches_client_drive(self):
        encoded = "file:///d%3A/a/my%20project/file%2523.ts"
        plain = "file:///D:/a/my%20project/file%2523.ts"
        expected = PureWindowsPath("D:/a/my project/file%23.ts")
        self.assertEqual(file_path(encoded, windows=True), expected)
        self.assertEqual(file_path(plain, windows=True), expected)

    def test_localhost_unc_and_unix_paths(self):
        self.assertEqual(
            file_path("file://server/share/a%23b", windows=True),
            PureWindowsPath("//server/share/a#b"),
        )
        self.assertEqual(
            file_path("file://localhost/work/file%20x", windows=False),
            PurePosixPath("/work/file x"),
        )


class ProjectReadinessTests(unittest.TestCase):
    def test_ready_notification_can_arrive_after_opening_a_document(self):
        client = Client.__new__(Client)
        client.messages = queue.Queue()
        client.project_ready = False
        for ready in [False, True]:
            client.messages.put({"method": "experimental/serverStatus", "params": {"quiescent": ready}})
        client.wait_for_rust_project(timeout=1)
        self.assertTrue(client.project_ready)
        client.notification({"method": "experimental/serverStatus", "params": {"quiescent": False}})
        with self.assertRaises(TimeoutError):
            client.wait_for_rust_project(timeout=0)
