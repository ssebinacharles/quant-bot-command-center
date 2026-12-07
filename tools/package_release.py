#!/usr/bin/env python3
"""Package a source release while preserving all prior cumulative snapshots.

Usage: python tools/package_release.py PRIOR_BUNDLE.zip OUTPUT.zip
No binaries, databases, local credentials or dependency caches are included.
"""
import argparse
import hashlib
import io
import json
import os
import stat
from pathlib import Path
import zipfile

EXCLUDED_DIRS = {'.git', 'target', 'node_modules', 'dist', '__pycache__', '.venv', '.pytest_cache'}


def archive_write(archive, name, data):
    """Portable readable files; retain executable entrypoints and stable ZIP metadata."""
    if isinstance(data, str):
        data = data.encode('utf-8')
    entry = zipfile.ZipInfo(name)
    entry.create_system = 3
    entry.compress_type = zipfile.ZIP_DEFLATED
    mode = 0o755 if data.startswith(b'#!') else 0o644
    entry.external_attr = (stat.S_IFREG | mode) << 16
    archive.writestr(entry, data)


def sources(root):
    for directory, dirs, files in os.walk(root, followlinks=False):
        dirs[:] = sorted(d for d in dirs if d not in EXCLUDED_DIRS and not (Path(directory)/d).is_symlink())
        for name in sorted(files):
            p = Path(directory)/name
            if p.is_symlink() or p.suffix in {'.pyc', '.db', '.sqlite', '.sqlite3'} or name.endswith(('-wal', '-shm', '.writer.lock')):
                continue
            if name.startswith('.env') and name not in {'.env.example', '.env.sample'}:
                continue
            if p.parent.name == 'broker-adapter' and name == 'config.json':
                continue
            yield p.relative_to(root).as_posix(), p.read_bytes()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('prior', type=Path)
    parser.add_argument('output', type=Path)
    args = parser.parse_args()
    root = Path(__file__).resolve().parents[1]
    if args.prior.resolve() == args.output.resolve():
        parser.error('Output must differ from prior bundle')
    version = json.loads((root/'frontend/package.json').read_text())['version']
    current = list(sources(root))
    with zipfile.ZipFile(args.prior) as prior:
        manifest = json.loads(prior.read('VERSION_MANIFEST.json'))
        if any(m['version'] == version for m in manifest):
            parser.error('Version already exists in prior bundle')
        history = {}
        for m in manifest:
            name = f"versions/snail-ai-v{m['version']}-source.zip"
            data = prior.read(name)
            if hashlib.sha256(data).hexdigest() != m['sha256']:
                raise ValueError(f'Prior snapshot hash mismatch: {name}')
            history[name] = data
    snapshot = io.BytesIO()
    with zipfile.ZipFile(snapshot, 'w', zipfile.ZIP_DEFLATED) as z:
        for name, data in current:
            archive_write(z, 'snail-ai/'+name, data)
    snapshot_data = snapshot.getvalue()
    manifest.append({'version': version, 'commit': None,
                     'sha256': hashlib.sha256(snapshot_data).hexdigest(),
                     'provenance': 'Local source implementation on the supplied prior cumulative bundle; not a Git commit'})
    args.output.parent.mkdir(parents=True, exist_ok=True)
    with zipfile.ZipFile(args.output, 'x', zipfile.ZIP_DEFLATED) as z:
        for name, data in history.items():
            archive_write(z, name, data)
        archive_write(z, f'versions/snail-ai-v{version}-source.zip', snapshot_data)
        for name, data in current:
            archive_write(z, 'current/'+name, data)
        archive_write(z, 'VERSION_MANIFEST.json', json.dumps(manifest, indent=2)+'\n')
        archive_write(z, 'START_HERE.txt', f'Snail AI cumulative source bundle. Current software: {version}.\n'
                   'Read current/README.md, current/docs/RELEASE_STATUS.md and current/docs/SYSTEM_FLOW.md.\n'
                   'Use current/; historical snapshots are not deployment alternatives.\n'
                   'Funded execution is unavailable. Actual MT5 acceptance and profitability remain unverified.\n')
    with zipfile.ZipFile(args.output) as z:
        assert z.testzip() is None
        for m in manifest:
            assert hashlib.sha256(z.read(f"versions/snail-ai-v{m['version']}-source.zip")).hexdigest() == m['sha256']
        for name, data in history.items():
            assert z.read(name) == data
        for name, data in current:
            mode = z.getinfo('current/'+name).external_attr >> 16
            assert stat.S_IMODE(mode) == (0o755 if data.startswith(b'#!') else 0o644)
    print(json.dumps({'output': str(args.output.resolve()), 'source_files': len(current),
                      'snapshots': len(manifest), 'sha256': hashlib.sha256(args.output.read_bytes()).hexdigest()}, indent=2))


if __name__ == '__main__':
    main()
