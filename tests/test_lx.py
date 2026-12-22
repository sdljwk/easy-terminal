"""Unit tests for 简单终端 (easy-terminal / lx)."""

from __future__ import annotations

import io
import json
import os
import tempfile
import unittest
from contextlib import redirect_stdout
from pathlib import Path
from unittest import mock

from lx import cli, hotkeys, parser, shell_init, shell_syntax, store


class TestShellSyntax(unittest.TestCase):
    def test_standalone_operators(self) -> None:
        self.assertEqual(shell_syntax.lookup_standalone_operator("2>&1")[0]["category"], "重定向")
        self.assertEqual(shell_syntax.lookup_standalone_operator("&&")[0]["category"], "控制")
        self.assertEqual(shell_syntax.lookup_standalone_operator("!!")[0]["category"], "历史")
        self.assertIsNotNone(shell_syntax.lookup_standalone_operator("${PORT:-8080}"))

    def test_detect_pipeline_and_redirection(self) -> None:
        items = shell_syntax.detect_shell_syntax("ps aux | grep nginx 2>&1 >> /tmp/a.log && echo $?")
        tokens = [x["token"] for x in items]
        self.assertIn("|", tokens)
        self.assertIn("2>&1", tokens)
        self.assertIn(">>", tokens)
        self.assertIn("&&", tokens)
        self.assertIn("$?", tokens)

    def test_ignores_single_quoted_literal(self) -> None:
        items = shell_syntax.detect_shell_syntax("echo 'a | b && c'")
        self.assertEqual(items, [])


class TestParser(unittest.TestCase):
    def setUp(self) -> None:
        self.bundle = store.load_runtime_bundle(include_project=False)

    def test_tar_flag_expansion(self) -> None:
        name, info, _ = parser.resolve_command_info("tar", self.bundle["commands"], self.bundle["aliases"])
        self.assertEqual(name, "tar")
        flags, _, _ = parser.expand_tokens_to_flags("tar", ["-xzvf", "a.tar.gz"], info, self.bundle["common_flags"])
        raw = [f[0] for f in flags]
        self.assertEqual(raw, ["-x", "-z", "-v", "-f"])

    def test_chmod_octal(self) -> None:
        desc = parser.parse_chmod_mode("755")
        self.assertIn("rwx", desc)
        self.assertIn("r-x", desc)

    def test_danger_detection(self) -> None:
        alerts = parser.detect_danger("rm -rf /tmp/test", self.bundle["danger_patterns"])
        self.assertTrue(len(alerts) >= 1)
        cloud_alerts = parser.detect_danger("virsh undefine vm1 --remove-all-storage", self.bundle["danger_patterns"])
        self.assertTrue(len(cloud_alerts) >= 1)

    def test_diagnose_failure_127(self) -> None:
        tips = parser.diagnose_command_failure("foo_missing --bar", 127)
        self.assertTrue(any("127" in t for t in tips))

    def test_split_pipeline_respects_quotes(self) -> None:
        segs = parser.split_pipeline_segments('echo "a|b" | grep a && ls')
        self.assertEqual(len(segs), 3)


class TestStoreAndPacks(unittest.TestCase):
    def test_core_and_cloud_packs_loaded(self) -> None:
        bundle = store.load_runtime_bundle(include_project=False)
        self.assertIn("tar", bundle["commands"])
        self.assertIn("virsh", bundle["commands"])
        self.assertIn("kubectl", bundle["commands"])
        self.assertGreaterEqual(len(bundle["commands"]), 120)

    def test_project_local_dict_discovery(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            root = Path(td)
            (root / ".git").mkdir()
            (root / ".lx.json").write_text(
                json.dumps({
                    "commands": {
                        "myproj": {
                            "etymology": "[M]y [P]roject Tool",
                            "zh": "项目专用脚本",
                            "flags": {},
                            "examples": [],
                        }
                    }
                }, ensure_ascii=False),
                encoding="utf-8",
            )
            sub = root / "nested" / "dir"
            sub.mkdir(parents=True)
            found = store.find_project_local_dict(sub)
            self.assertEqual(found, (root / ".lx.json").resolve())


class TestHotkeysAndInit(unittest.TestCase):
    def test_hotkey_protected_key_rejected(self) -> None:
        with self.assertRaises(ValueError):
            hotkeys.parse_hotkey_spec("ctrl+c")

    def test_hotkey_valid_alt_and_ctrl(self) -> None:
        norm, z_s, b_s = hotkeys.parse_hotkey_spec("alt+k")
        self.assertEqual(norm, "alt+k")
        self.assertIn(r"\ek", z_s)
        self.assertIn(r"\ek", b_s)

    def test_init_scripts_contain_hooks_and_noglob(self) -> None:
        zsh = shell_init.generate_zsh_init("/usr/local/bin/lx")
        self.assertIn("noglob _lx_run", zsh)
        self.assertIn("_lx_preexec_hook", zsh)
        self.assertIn("LX_LAST_CMD", zsh)
        bash = shell_init.generate_bash_init("/usr/local/bin/lx")
        self.assertIn("_lx_bash_capture_last", bash)
        self.assertIn("LX_LAST_CMD", bash)


class TestCLISmoke(unittest.TestCase):
    def test_cli_shell_operator_and_command(self) -> None:
        buf = io.StringIO()
        with redirect_stdout(buf):
            cli.main(["2>&1"])
        self.assertIn("2>&1", buf.getvalue())

        buf2 = io.StringIO()
        with redirect_stdout(buf2):
            cli.main(["tar", "-xzvf"])
        out = buf2.getvalue()
        self.assertIn("tar", out)
        self.assertIn("-x", out)

    def test_cli_fix_with_env_history(self) -> None:
        buf = io.StringIO()
        with mock.patch.dict(os.environ, {"LX_LAST_CMD": "docker ps", "LX_LAST_EXIT": "1"}):
            with redirect_stdout(buf):
                cli.main(["--fix"])
        self.assertIn("Docker", buf.getvalue())


if __name__ == "__main__":
    unittest.main()
