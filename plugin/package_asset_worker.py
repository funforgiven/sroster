"""Prepare the optional SrosterAssets directory for a phBot installation."""

import argparse
from pathlib import Path
import re
import shutil
import subprocess
import sys
import venv
import zipfile


HERE = Path(__file__).resolve().parent
TOOLS = ("client_textures", "import_cave_minimap", "import_minimap", "nav_binary", "route_dungeon",
         "route_events", "route_objects", "route_search", "route_terrain", "route_walk",
         "silkroad_3d", "world3d_catalog", "world3d_terrain")


def package(destination, windows_python=None, wheelhouse=None):
    destination.mkdir(exist_ok=False, parents=True)
    runtime = destination / "python"
    dependencies = destination / "dependencies"
    if windows_python:
        # This is the official x64 Windows embeddable distribution from python.org.
        with zipfile.ZipFile(windows_python) as archive:
            if any(any(ch in name for ch in "/\\:") or name in (".", "..") for name in archive.namelist()):
                raise ValueError("Expected the flat Python embeddable archive")
            archive.extractall(runtime)
        matches = list(runtime.glob("python*._pth"))
        if len(matches) != 1 or not (runtime / "python.exe").is_file():
            raise ValueError("Expected the Windows embeddable Python executable and path file")
        path_file, = matches
        match = re.fullmatch(r"python(3)([0-9]{2})\._pth", path_file.name)
        if not match:
            raise ValueError("Unsupported Python runtime tag")
        with path_file.open("a", encoding="ascii") as output:
            output.write("\n..\\dependencies\n..\\tools\n")
        interpreter = ["--python-platform", "x86_64-pc-windows-msvc", "--python-version", f"{match[1]}.{match[2]}"]
    else:
        if sys.platform == "win32":
            raise ValueError("Build the Windows worker with an embeddable Python archive")
        venv.EnvBuilder().create(runtime)
        interpreter = ["--python", str(runtime / "bin" / "python")]
    pip = ["uv", "pip", "install", "--target", str(dependencies), "--only-binary", ":all:",
           "--no-deps", "-r", str(HERE / "asset-worker-requirements.txt"), *interpreter]
    if wheelhouse:
        pip.extend(["--no-index", "--find-links", str(wheelhouse)])
    subprocess.run(pip, check=True)
    tools = destination / "tools"
    tools.mkdir()
    for module in TOOLS:
        shutil.copyfile(HERE.parent / "backend" / "tools" / f"{module}.py", tools / f"{module}.py")
    shutil.copyfile(HERE / "native_asset_worker.py", destination / "native_asset_worker.py")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("destination", type=Path, help="New output directory named SrosterAssets")
    parser.add_argument("--windows-python", type=Path, help="Official x64 Windows embeddable CPython ZIP")
    parser.add_argument("--wheelhouse", type=Path, help="Use a directory with locally verified dependency wheels")
    args = parser.parse_args()
    package(args.destination.resolve(), args.windows_python, args.wheelhouse)
