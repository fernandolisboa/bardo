"""The parts of the kit that no run on the workflow's machine would show wrong.

    python -m unittest discover e2e/kit
"""

import json
import os
import tempfile
import unittest
import zipfile
from pathlib import Path

import kit


HERE = Path(__file__).resolve().parent


class InAFolder(unittest.TestCase):
    def setUp(self):
        self.before, held = os.getcwd(), tempfile.TemporaryDirectory()
        self.addCleanup(held.cleanup)
        self.addCleanup(os.chdir, self.before)
        self.folder = Path(held.name)
        os.chdir(self.folder)


class Report(InAFolder):
    def test_names_and_folders_of_the_person_are_taken_out(self):
        text = {"video": "C:\\Users\\maria\\kit\\a.mp4", "said": "maria's Canary, primaria, C:/users/Maria/kit"}
        (self.folder / "a.json").write_text(json.dumps(text) + "\n> ffmpeg -i my-take/Me at home.mov")
        words = [("Me at home.mov", "<file>"), ("C:\\Users\\maria", "<folder>"), ("C:\\\\Users\\\\maria", "<folder>"),
                 ("C:/Users/maria", "<folder>"), ("maria", "<name>")]
        kit.scrub(self.folder, words)
        left = (self.folder / "a.json").read_text()
        self.assertNotIn("maria's", left)
        self.assertNotIn("Users", left)
        self.assertNotIn("users", left)
        self.assertNotIn("Me at home", left)
        self.assertIn("primaria", left)

    def test_a_large_report_loses_its_largest_pictures_and_never_its_numbers(self):
        inside = self.folder / "report"
        inside.mkdir()
        (inside / "small.jpg").write_bytes(os.urandom(1000))
        (inside / "large.jpg").write_bytes(os.urandom(50_000))
        (inside / "summary.md").write_bytes(os.urandom(3000))
        left_out = kit.pack(inside, self.folder / "report.zip", limit=10_000)
        self.assertEqual(left_out, ["large.jpg"])
        self.assertEqual(sorted(zipfile.ZipFile(self.folder / "report.zip").namelist()), ["small.jpg", "summary.md"])


class Steps(InAFolder):
    def test_a_step_that_fails_does_not_stop_the_next(self):
        os.environ["KIT_REPORT_DIR"] = str(self.folder)
        self.addCleanup(os.environ.pop, "KIT_REPORT_DIR")
        run = kit.Kit("run")
        ran = []

        def broken(_):
            run.command("python3" if not kit.WINDOWS else "python", "-c", "print('the driver is old'); raise SystemExit(3)")

        run.step(1, 3, "broken", "one", broken)
        run.step(2, 3, "unread", "two", lambda _: {}["missing"])
        run.step(3, 3, "good", "three", lambda _: ran.append(1))
        self.assertFalse(run.finish())
        self.assertEqual(ran, [1])
        summary = zipfile.ZipFile(self.folder / "report.zip").read("summary.md").decode()
        self.assertIn("the driver is old", summary)
        self.assertIn("| good | done |", summary)

    def test_a_stopped_program_leaves_what_it_said_and_an_unreachable_desktop_leaves_the_zip(self):
        os.environ["KIT_REPORT_DIR"] = str(self.folder / "nowhere")
        self.addCleanup(os.environ.pop, "KIT_REPORT_DIR")
        run = kit.Kit("run")
        slow = "import time; print('half way', flush=True); time.sleep(60)"
        run.step(1, 1, "slow", "one", lambda _: run.command(kit.sys.executable, "-c", slow, minutes=0.05))
        self.assertFalse(run.finish())
        report = zipfile.ZipFile(run.results / "report.zip")
        self.assertIn("\nhalf way\n", report.read("slow/log.txt").decode())
        self.assertIn("was stopped after", report.read("summary.md").decode())

    def test_the_release_is_never_the_latest(self):
        # Bardo's updater and the guide's download links follow the latest.
        workflow = (HERE.parents[1] / ".github/workflows/hardware-kit.yml").read_text(encoding="utf-8")
        create = workflow.split("gh release create", 1)[1]
        self.assertIn("--prerelease", create)
        self.assertIn("--latest=false", create)
        # GitHub refused it once main's workflows had moved on.
        self.assertNotIn("--target", create)

    def test_the_card_is_told_from_the_fallback(self):
        text = (
            "face on DirectMl: in [] out []\n"
            "warping_module on Cpu (DirectML failed: no device): in [] out []\n"
        )
        self.assertEqual(kit.on_directml(text), (1, 1))
        self.assertFalse(kit.on_card(text, "warping_module"))
        # A variant on the card says nothing of the one that is not.
        self.assertFalse(kit.on_card(text + "warping_module_fp16 on DirectMl: in []", "warping_module"))
        self.assertTrue(kit.on_card("warping_module on DirectMl: in [] out []", "warping_module"))


if __name__ == "__main__":
    unittest.main()
