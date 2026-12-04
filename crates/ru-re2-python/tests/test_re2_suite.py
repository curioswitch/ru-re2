"""Runs RE2's own python/re2_test.py with `re2` as ru_re2."""

from __future__ import annotations

import importlib.util
import pathlib
import sys
import unittest

import pytest

import ru_re2

# Extracted from RE2's release archive by crates/re2-oracle's build script.
SUITE = (
    pathlib.Path(__file__).parents[2] / "re2-oracle/third_party/re2/python/re2_test.py"
)

# Rows 6 and 12 fail at compilation, before the unsupported methods of row 22.
COMPILE_ERRORS = {
    "Re2CompileTest.test_compile2": "invalid named capture group: (?P<中文>".encode(),
    "Re2CompileTest.test_possiblematchrange12": rb"invalid escape sequence: \C",
}
UNSUPPORTED = {
    "Re2CompileTest.test_programfanout_reverseprogramfanout",
    *(f"Re2CompileTest.test_possiblematchrange{n}" for n in range(14) if n != 12),
    "FilterTest.test_match",
    "FilterTest.test_issue_484",
}


class Result(unittest.TestResult):
    """Accept only the specific errors in the compatibility guide."""

    def __init__(self):
        super().__init__()
        self.expected = set()

    def addError(self, test, err):  # noqa: N802 - unittest.TestResult override
        name = test.id().split()[0].removeprefix("re2_test.")
        kind, error, _ = err
        if (name in UNSUPPORTED and kind is NotImplementedError) or (
            name in COMPILE_ERRORS
            and kind is ru_re2.error
            and error.args == (COMPILE_ERRORS[name],)
        ):
            self.expected.add(name)
        else:
            super().addError(test, err)


@pytest.fixture
def suite(monkeypatch):
    if not SUITE.exists():
        pytest.fail("no RE2 sources: run cargo build -p re2-oracle --features sources")
    monkeypatch.setitem(sys.modules, "re2", ru_re2)
    spec = importlib.util.spec_from_file_location("re2_test", SUITE)
    module = importlib.util.module_from_spec(spec)
    # absltest looks the test classes' module up.
    monkeypatch.setitem(sys.modules, "re2_test", module)
    spec.loader.exec_module(module)
    # This test reads the private functools cache before it even calls purge().
    # test_api.test_purge checks the public behavior using pattern identity.
    module.Re2RegexpTest.test_purge = unittest.skip("google-re2 cache internals")(
        module.Re2RegexpTest.test_purge
    )
    return unittest.defaultTestLoader.loadTestsFromModule(module)


# The suite also tests the stdlib's re, which warns about positional arguments.
@pytest.mark.filterwarnings("ignore:'(count|maxsplit)' is passed:DeprecationWarning")
def test_re2_suite(suite):
    result = Result()
    suite.run(result)
    assert result.wasSuccessful(), "\n".join(
        trace for _, trace in result.failures + result.errors
    )
    assert result.expected == UNSUPPORTED | COMPILE_ERRORS.keys()
    assert [test.id() for test, _ in result.skipped] == [
        "re2_test.Re2RegexpTest.test_purge"
    ]
    assert result.testsRun == 243
