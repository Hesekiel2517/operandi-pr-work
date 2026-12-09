# The standard library a script can count on, and help(operandi) (pydoc
# reads every function's text). Run inside Operandi: by the operandi-python
# tests, and against a built app by scripts/check-bundled-python.sh.
import importlib
names = '''inspect dis pydoc json re math datetime decimal fractions statistics random
collections itertools functools pathlib os sys struct array zlib hashlib ssl sqlite3 csv
unicodedata typing dataclasses enum asyncio threading subprocess tempfile textwrap copy
pickle io time _opcode'''.split()
missing = []
for n in names:
    try:
        importlib.import_module(n)
    except Exception as err:
        missing.append(f'{n}: {err}')
import pydoc, operandi
text = pydoc.render_doc(operandi, renderer=pydoc.plaintext)
has_help = 'mesh_get' in text and 'undo_group' in text
print('missing', missing)
print('help', has_help)

# The headless package check also verifies where the interpreter looked.
if 'expected_home' in globals():
    import pathlib
    import site
    import sys

    home = pathlib.Path(expected_home).resolve()
    assert pathlib.Path(sys.prefix).resolve() == home, (
        f"Python home is {sys.prefix}, expected {home}"
    )
    assert not missing, missing
    assert has_help, "operandi help is incomplete"
    paths = {pathlib.Path(p).resolve() for p in sys.path}
    packages = [pathlib.Path(p).resolve() for p in site.getsitepackages([str(home)])]
    assert any(p.name == 'site-packages' and p.is_dir() and p in paths for p in packages), (
        "Bundled site-packages is missing from sys.path"
    )
    print(f"Bundled Python {sys.version.split()[0]} OK ({home})")
