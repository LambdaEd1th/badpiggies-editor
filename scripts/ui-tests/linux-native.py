"""Exercise the GTK host, native file chooser and wgpu viewport in an isolated X session."""

import argparse
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time


def exercise(args):
    import pyatspi as at
    from gi.repository import GLib
    from PIL import Image, ImageChops

    def command(*parts):
        return subprocess.check_output([str(p) for p in parts], text=True).strip()

    args.output.mkdir(parents=True, exist_ok=True)
    wm = subprocess.Popen(["openbox"])
    app = subprocess.Popen([args.binary])
    try:
        def wait(description, probe):
            end = time.monotonic() + 45
            while time.monotonic() < end:
                if app.poll() is not None:
                    raise RuntimeError(f"Editor exited with {app.returncode} while waiting for {description}")
                try:
                    value = probe()
                    if value:
                        return value
                except GLib.Error:
                    pass  # A virtualized row or a file chooser may have just closed.
                time.sleep(0.12)
            if description != "GTK main window":
                capture("failure")
            raise TimeoutError(description)

        desktop = at.Registry.getDesktop(0)

        def find(parent, role, name=None):
            return at.findDescendant(parent, lambda n: n.getRoleName() == role and
                                     (name is None or n.name == name))

        root = wait("GTK main window", lambda: find(desktop, "frame", "Bad Piggies Editor"))
        window = command("xdotool", "search", "--onlyvisible", "--pid", app.pid,
                         "--name", "^Bad Piggies Editor$").splitlines()[0]

        def click_node(node):
            r = node.queryComponent().getExtents(at.WINDOW_COORDS)
            assert r.width > 0 and r.height > 0, f"No visible bounds for {node.name}"
            command("xdotool", "mousemove", "--window", window, r.x + r.width // 2,
                    r.y + r.height // 2, "click", "1")

        def click(name, role="button"):
            click_node(wait(name, lambda: find(root, role, name)))

        def capture(name):
            path = args.output / f"linux-{name}.png"
            command("import", "-window", window, path)
            with Image.open(path) as img:
                return img.convert("RGB")

        def open_file(label, path):
            click("File")
            click(label, "menu item")
            chooser = wait("system file chooser", lambda: find(desktop, "dialog", "Pick a File"))
            wait("active file chooser", lambda: command("xdotool", "getactivewindow", "getwindowname") == chooser.name)
            command("xdotool", "key", "ctrl+l")
            wait("location entry", lambda: at.findDescendant(chooser, lambda n:
                n.getRoleName() == "text" and n.getState().contains(at.STATE_FOCUSED)))
            # Paste the whole path atomically: GTK autocompletes partial paths.
            subprocess.run(["xclip", "-selection", "clipboard", "-in"],
                           input=str(path), check=True, text=True)
            command("xdotool", "key", "--clearmodifiers", "ctrl+a", "ctrl+v", "Return")
            wait(f"document tab {path.name}", lambda: find(root, "page tab", path.name))

        wait("empty workspace", lambda: find(root, "button", "Open file"))
        capture("workspace")
        click("Settings")
        wait("settings content", lambda: find(root, "label", "LambdaEd1th"))
        capture("settings")
        click("Close")

        open_file("Import XML Save\u2026", Path(__file__).resolve().parent / "fixtures/Progress.xml")

        capture("save-table")
        for column, expected in [("Key", ["coins", "stars"]), ("Value", ["42", "3"])]:
            cells = at.findAllDescendants(root, lambda n: n.name == column and n.getRoleName() == "text")
            assert len(cells) == len(expected), f"Wrong number of {column} fields"
            for node, value in zip(cells, expected):
                click_node(node)
                command("xdotool", "key", "ctrl+a", "ctrl+c")
                assert command("xclip", "-selection", "clipboard", "-o") == value, column
        open_file("Open Level File\u2026", args.level)
        wait("populated object tree", lambda: find(root, "tree item", "CameraSystem"))

        def terrain_sample(img):
            w, h = img.size
            return img.crop((w * 0.32, h * 0.35, w * 0.57, h * 0.60)).resize((160, 100))

        def textured_frame(name):
            image = capture(name)
            sample = terrain_sample(image)
            colors = {tuple(c >> 4 for c in pixel) for pixel in sample.getdata()}
            return (sample, image.size) if len(colors) > 30 else None

        before, (w, h) = wait("textured GPU frame", lambda: textured_frame("level"))

        def pointer_label():
            node = at.findDescendant(root, lambda n: n.getRoleName() == "label" and n.name.startswith("X "))
            return node.name if node else None

        def world_x(x):
            previous = pointer_label()
            command("xdotool", "mousemove", "--window", window, x, h // 2)
            current = wait("changed pointer readout", lambda: (
                label if (label := pointer_label()) != previous else None))
            return float(current.split()[1])

        def world_span():
            return abs(world_x(w // 2 - 100) - world_x(w // 2 + 100))

        initial_span = world_span()
        command("xdotool", "click", "--repeat", "3", "4")

        def zoom_changed():
            frame = textured_frame("zoom")
            if not frame:
                return False
            diff = ImageChops.difference(before, frame[0])
            return sum(max(pixel) > 16 for pixel in diff.getdata()) > diff.width * diff.height * 0.1

        wait("zoom changed pixels inside the terrain", zoom_changed)
        zoomed_span = world_span()
        assert 0 < zoomed_span < initial_span, f"Wheel up should zoom in: {initial_span} -> {zoomed_span}"
        def check_pan(button, name, key=None):
            world_x(w // 2 - 10)
            start = world_x(w // 2)
            if key:
                command("xdotool", "keydown", key)
            command("xdotool", "mousedown", button)
            try:
                for step in range(1, 7):
                    command("xdotool", "mousemove", "--window", window, w // 2 + step * 15, h // 2)
                    time.sleep(0.04)
            finally:
                command("xdotool", "mouseup", button)
                if key:
                    command("xdotool", "keyup", key)
            after_pan = world_x(w // 2)
            pixels = (start - after_pan) * 200 / zoomed_span
            assert abs(pixels - 90) < 2, f"{name} drag moved {pixels:.1f}px instead of 90px"
            print(f"{name} drag moved {pixels:.1f}px")

        print(f"World units across 200 pixels: {initial_span:.2f} -> {zoomed_span:.2f}")
        click("Box Select (M)")
        check_pan("2", "Middle")
        check_pan("3", "Right")
        check_pan("1", "Space", "space")
        click("Pan (H)")
        check_pan("1", "Primary")
        click("Select (V)")
        click("Search objects", "text")
        command("xdotool", "key", "ctrl+a", "type", "--clearmodifiers", "e2dTerrainBase")
        click("e2dTerrainBase", "tree item")
        wait("terrain inspector", lambda: find(root, "label", "Terrain Data"))
        click("Draw Terrain (P)")
        wait("terrain drawing presets", lambda: find(root, "button", "Rectangle"))
        capture("terrain-tools")
        print(f"GTK file import, save table, terrain inspector and GPU input passed: {args.output}")
    finally:
        for proc in (app, wm):
            if proc.poll() is None:
                proc.terminate()
            try:
                proc.wait(timeout=5)
            except subprocess.TimeoutExpired:
                proc.kill()
                proc.wait()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("level", type=Path, help="Episode 1 Level_05_data.bytes")
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    args.binary = args.binary.resolve(strict=True)
    args.level = args.level.resolve(strict=True)
    if os.environ.get("BP_GTK_PRIVATE_DISPLAY") == "1":
        exercise(args)
    else:
        # Never send xdotool input to a developer's actual desktop.
        with tempfile.TemporaryDirectory(prefix="bp-gtk-") as temp:
            config = Path(temp) / "config"
            portal_config = config / "xdg-desktop-portal"
            portal_config.mkdir(parents=True)
            (portal_config / "portals.conf").write_text("[preferred]\ndefault=gtk\n")
            env = dict(os.environ, BP_GTK_PRIVATE_DISPLAY="1", GDK_BACKEND="x11", HOME=temp,
                       GTK_A11Y="atspi", XDG_CURRENT_DESKTOP="GNOME", LC_ALL="C.UTF-8",
                       XDG_CONFIG_HOME=str(config), XDG_RUNTIME_DIR=temp)
            sys.exit(subprocess.call(["xvfb-run", "-a", "-s", "-screen 0 1680x1050x24",
                                      "dbus-run-session", "--", sys.executable, __file__,
                                      args.binary, args.level, args.output.resolve()], env=env))
