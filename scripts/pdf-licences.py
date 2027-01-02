"""Writes the licences of everything inside crisp-pdf.wasm into one text file.

    python scripts/pdf-licences.py <folder made by "cargo vendor"> <text file to write>

Called by scripts/build-pdf.ps1. Where a part offers a choice of licences, its MIT one is used.
Fails when a part comes without a licence, so that none is left out unnoticed.
"""
import json, pathlib, re, subprocess, sys

vendor, out = pathlib.Path(sys.argv[1]), pathlib.Path(sys.argv[2])
crate = pathlib.Path(__file__).resolve().parent.parent / 'crates' / 'crisp-pdf'
tree = subprocess.run(['cargo', 'tree', '--offline', '--locked', '--target', 'wasm32-unknown-unknown', '-e', 'normal', '--prefix', 'none', '--format', '{p}|{l}'],
                      cwd=crate, capture_output=True, text=True, encoding='utf-8', check=True).stdout
parts = sorted({re.match(r'(\S+) v(\S+)[^|]*\|(.*)', line).groups() for line in tree.splitlines() if line.strip()})
parts = [(n, v, l.replace(' (*)', '').strip()) for n, v, l in parts if n != 'crisp-pdf']
# These say their licence in Cargo.toml and keep its text with a part next to them.
beside = {'alloc-stdlib': 'alloc-no-stdlib'}
order = ['LICENSE-MIT', 'LICENSE-MIT.md', 'LICENSE', 'LICENSE.md', 'LICENSE.txt', 'COPYING']
texts = {}
for name, version, licence in sorted(set(parts)):
    source = beside.get(name, name)
    folder = next((f for f in (vendor / f'{source}-{version}', vendor / source) if f.is_dir()), None)
    if not folder:
        sys.exit(f'{name} {version} is not in {vendor}')
    # The plain folder name belongs to the newest version when there are several.
    own = json.dumps(version) in (folder / 'Cargo.toml').read_text('utf-8') if source == name else True
    found = [f for f in order if (folder / f).is_file()]
    if not own or not found:
        sys.exit(f'no licence found for {name} {version} ({licence})')
    files = [found[0]] + [str(f.relative_to(folder)) for f in sorted((folder / 'assets').glob('*')) if 'LICENSE' in f.name.upper() and 'FOXIT' not in f.name]  # those fonts are not built in
    for f in files:
        text = '\n'.join(line.rstrip() for line in (folder / f).read_text('utf-8', errors='replace').strip().splitlines())
        texts.setdefault(text, []).append(f'{name} {version}' + ('' if f == found[0] else f' ({pathlib.Path(f).name}, for data inside it)'))
lines = ['The PDF reader (WebKit.resources\\pdf\\crisp-pdf.wasm) is made of Crisp\'s own code and these parts by others, unchanged.',
         f'{len(set(parts))} parts, each with its licence below. Exact versions: crates/crisp-pdf/Cargo.lock in the Crisp source repository.', '']
for text, who in sorted(texts.items(), key=lambda t: t[1]):
    lines += ['=' * 100, ', '.join(who), '=' * 100, '', text, '']
out.write_text('\n'.join(lines), 'utf-8', newline='\r\n')
print(f'{len(set(parts))} parts, {len(texts)} different licence texts, {out.stat().st_size} bytes')
