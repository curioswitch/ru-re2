# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
"""Test built ru-re2 wheels on each supported interpreter in a fresh environment.

Usage after fetching RE2's test suite with cargo build -p re2-oracle --features sources:
    uv run scripts/check_wheels.py dist/*.whl
"""

from __future__ import annotations

import os
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent / "crates" / "ru-re2-python"

# Always name the variant, a bare version can resolve to either.
PYTHON_REQUESTS = {
    "cp311-abi3": ("3.11+gil", "3.12+gil", "3.13+gil", "3.14+gil", "3.15+gil"),
    "cp314-cp314t": ("3.14+freethreaded",),
    "cp315-abi3.abi3t": ("3.15+gil", "3.15+freethreaded"),
}


def check(wheel: Path, request: str, envs: Path) -> None:
    """Install the wheel and run the tests against it."""
    print(f"== {wheel.name} on Python {request}", flush=True)  # noqa: T201
    venv = envs / wheel.stem / request
    python = venv / ("Scripts/python.exe" if os.name == "nt" else "bin/python")
    # uv can select an installed +gil interpreter but needs the plain version
    # to download it. The musllinux image already provides all interpreters.
    if os.environ.get("UV_PYTHON_DOWNLOADS") != "never":
        subprocess.run(  # noqa: S603
            ["uv", "python", "install", "--no-bin", request.removesuffix("+gil")],  # noqa: S607
            check=True,
        )

    sync = ["uv", "sync", "-q", "--locked", "--only-group", "test", "--python", request]
    env = {**os.environ, "UV_PROJECT_ENVIRONMENT": str(venv)}
    env.pop("VIRTUAL_ENV", None)
    subprocess.run(sync, check=True, cwd=ROOT, env=env)  # noqa: S603
    subprocess.run(  # noqa: S603
        ["uv", "pip", "install", "-q", "--python", python, wheel],  # noqa: S607
        check=True,
    )
    # Keep the source checkout off sys.path so we test the installed wheel.
    subprocess.run(  # noqa: S603
        [python, "-I", "-m", "pytest", "-q", "-p", "no:cacheprovider", "tests"],
        check=True,
        cwd=ROOT,
    )


def main() -> None:
    """Check the wheels given on the command line."""
    if not sys.argv[1:]:
        sys.exit("Usage: uv run scripts/check_wheels.py dist/*.whl")
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as envs:
        for arg in sys.argv[1:]:
            wheel = Path(arg).resolve()
            _, _, python_tag, abi_tag, _ = wheel.stem.split("-")
            for request in PYTHON_REQUESTS[f"{python_tag}-{abi_tag}"]:
                check(wheel, request, Path(envs))


if __name__ == "__main__":
    main()
