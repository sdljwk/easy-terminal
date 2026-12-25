"""Run after building both Rust editions. Pass debug or release as the first argument."""
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
PROFILE = sys.argv[1] if len(sys.argv) > 1 else 'release'


def verify(base, exe, home):
    english = exe == 'lx-en'
    binary = base / 'target' / PROFILE / exe

    def run(*args):
        return subprocess.check_output(
            [binary, *args], cwd=home, stdin=subprocess.DEVNULL, text=True,
            env={'HOME': home, 'LANG': 'C', 'PATH': '/usr/bin:/bin', 'COLUMNS': '94'}
        )

    packs = [json.loads(p.read_text()) for p in (base / 'packs').glob('*.json')]
    names = [k for p in packs for k in p['commands']]
    assert len(packs) == 12 and len(names) == len(set(names)) == 356
    assert '356' in run('--help') and '2.2.0' in run('--version')
    for k in names:
        output = run(k)
        assert ('[offline]' if english else '离线词库') in output, (k, output)
        if english:
            assert not re.search('[一-龥]', output), k
    terms = (base / 'reference.tsv').read_text().splitlines()
    for row in terms:
        kind, key, label, detail = row.split('\t')
        for output in (run(key), run('--' + kind, key)):
            assert label in output and detail[:8] in output, (key, output)
    rules = (base / 'contexts.tsv').read_text().splitlines()
    for row in rules:
        prefix, flag, root, detail = row.split('\t')
        output = run(*prefix.split(), flag)
        assert root in output and detail[:8] in output, (prefix, flag, output)
    assert 'EACCES' in run('--error', 'bash: ./app: Permission denied')
    assert 'e[X]tract' in run('tar', '-xzvf')
    assert ('WARNING' if english else '高危预警') in run('rm -rf /tmp/example')
    assert '2>&1' in run('2>&1')
    for shell in ('bash', 'zsh'):
        subprocess.run([shell, '-n'], input=run('init', shell), text=True, check=True)
    run('--packs', 'disable', 'gaming')
    assert '352' in run('--help')
    run('--packs', 'enable', 'gaming')
    assert '356' in run('--help')
    assert (Path(home) / '.local/share' / exe / 'notebook.json').exists()
    print(exe, len(names), 'commands,', len(terms), 'topics,', len(rules), 'context rules OK')
    return set(names)


if __name__ == '__main__':
    with tempfile.TemporaryDirectory() as home:
        zh = verify(ROOT, 'lx', home)
        en = verify(ROOT / 'english', 'lx-en', home)
        assert zh == en
