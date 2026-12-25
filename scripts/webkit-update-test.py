# Tests webkit-update.py on the update Crisp really made for 0.13.0 (WebKit of 2026-12-12 to 2026-12-18),
# without a download and without touching the checkout. Needs both commits in third_party\WebKit
# (the older one as the tag crisp-base-2026-12-12).
# The steps that change files (switch, finish, back) run on a small made-up repository in a temporary folder.
# Usage: python scripts/webkit-update-test.py [small]     (small: only the made-up repository, a few seconds)
import importlib.util, os, shutil, subprocess, sys, tempfile, time

here = os.path.dirname(os.path.abspath(__file__))
spec = importlib.util.spec_from_file_location('wu', os.path.join(here, 'webkit-update.py'))
wu = importlib.util.module_from_spec(spec)
spec.loader.exec_module(wu)
OLD, NEW = 'crisp-base-2026-12-12^{commit}', '3d47c8ac574a23aaa7649aef2a53993ddea1d5d7'
results = []


def check(name, ok, detail=''):
    results.append(bool(ok))
    print(f"{'PASS' if ok else 'FAIL'}  {name}  ({detail})")


def patches_at(commit, to):
    os.makedirs(to)
    names = subprocess.run(['git', '-C', wu.REPO, 'ls-tree', '--name-only', commit, 'patches/webkit/'], capture_output=True, text=True, check=True).stdout.split()
    for n in names:
        if n.endswith('.patch'):
            with open(os.path.join(to, os.path.basename(n)), 'wb') as f:
                f.write(subprocess.run(['git', '-C', wu.REPO, 'show', f'{commit}:{n}'], capture_output=True, check=True).stdout)
    return [os.path.join(to, os.path.basename(n)) for n in names if n.endswith('.patch')]


def small(work):
    """A whole update on a made-up repository: one patch fits, one conflicts, one needs a fix after switching."""
    saved = {k: getattr(wu, k) for k in ('REPO', 'WK', 'WORK', 'PATCHES', 'BASE_FILE', 'BIN')}
    wu.REPO, wu.WK, wu.WORK = work, os.path.join(work, 'wk'), os.path.join(work, 'state')
    wu.PATCHES, wu.BIN = os.path.join(work, 'patches'), os.path.join(wu.WK, 'WebKitBuild', 'Release', 'bin')
    wu.BASE_FILE = os.path.join(wu.PATCHES, 'BASE')
    os.makedirs(wu.PATCHES)
    os.makedirs(wu.BIN)

    def put(path, text):
        full = os.path.join(wu.WK, *path.split('/'))
        os.makedirs(os.path.dirname(full), exist_ok=True)
        open(full, 'w', newline='\n').write(text)

    def read(path):
        full = os.path.join(wu.WK, *path.split('/'))
        return open(full, newline='').read() if os.path.exists(full) else None

    def patch(name):
        wu.git('add', '-A', 'Source')
        wu.git('diff', '--cached', '--output=' + os.path.join(wu.PATCHES, name))
        wu.git('commit', '-qm', name)
    lines = [f'line {i}\n' for i in range(30)]
    wu.git('init', '-q')
    wu.git('config', 'core.autocrlf', 'false')
    put('.gitignore', 'WebKitBuild/\n')
    for f in 'abc':
        put(f'Source/{f}.cpp', ''.join(lines))
    put('LayoutTests/t.html', 'test')
    wu.git('add', '-A')
    wu.git('commit', '-qm', 'old')
    old = wu.git('rev-parse', 'HEAD').strip()
    put('Source/a.cpp', ''.join(lines[:3] + ['ours a\n'] + lines[4:]))
    put('Source/new.cpp', 'ours new\n')
    patch('0001-a.patch')
    put('Source/b.cpp', ''.join(lines[:3] + ['ours b\n'] + lines[4:]))
    patch('0002-b.patch')
    patched = {f: read(f'Source/{f}.cpp') for f in ('a', 'b', 'c', 'new')}
    wu.git('checkout', '-q', old)
    put('Source/b.cpp', ''.join(lines[:3] + ['theirs b\n'] + lines[4:]))
    put('Source/c.cpp', 'theirs c\n')
    put('LayoutTests/t.html', 'test 2')
    wu.git('commit', '-qam', 'new')
    new = wu.git('rev-parse', 'HEAD').strip()
    wu.git('checkout', '-q', old)
    for f, text in patched.items():
        put(f'Source/{f}.cpp', text)
    open(wu.BASE_FILE, 'w').write(f'{old} {wu.date_of(old)}\n')
    open(os.path.join(work, 'README.md'), 'w').write(f'fetch WebKit.git {old} now')
    open(os.path.join(wu.BIN, 'WebKit2.dll'), 'w').write('built old')
    before = wu.checkout_tree()

    def refused(call, *args):
        try:
            call(*args)
        except SystemExit as e:
            return bool(e.code)
        return False
    code = wu.cmd_fit(new)
    check('small: a conflict stops the update', code == 1 and refused(wu.cmd_switch) and wu.checkout_tree() == before, 'switch refused, nothing changed')
    mark = os.path.join(wu.WORK, new[:9], 'resolve', '0002-b', 'Source', 'b.cpp')
    check('small: both sides are in the file to solve', all(x in open(mark + '.conflict').read() for x in ('ours b', 'theirs b')), os.path.basename(mark) + '.conflict')
    solved = ''.join(lines[:3] + ['both b\n'] + lines[4:])
    open(mark, 'w', newline='\n').write(solved)
    check('small: solved, it fits', wu.cmd_fit(new) == 0, '')
    put('Source/a.cpp', patched['a'] + 'not in a patch\n')
    check('small: a stray change stops switch', refused(wu.cmd_switch) and read('Source/a.cpp').endswith('not in a patch\n') and not wu.load('switched.json'), 'the change is still there')
    put('Source/a.cpp', patched['a'])

    def is_new():
        return (read('Source/a.cpp'), read('Source/b.cpp'), read('Source/c.cpp'), read('Source/new.cpp'), read('LayoutTests/t.html')) == (patched['a'], solved, 'theirs c\n', 'ours new\n', 'test 2')
    # A file in no patch that was edited and put back: the same text with a new date.
    os.utime(os.path.join(wu.WK, 'Source', 'c.cpp'), (1e9, 1e9))
    check('small: a file with only a new date does not stop switch', not refused(wu.cmd_switch) and is_new(), 'c.cpp')
    check('small: switch gives the merged source', is_new() and wu.git('rev-parse', 'HEAD').strip() == new, '')
    open(os.path.join(wu.BIN, 'WebKit2.dll'), 'w').write('built new, broken')
    put('Source/a.cpp', patched['a'] + 'a fix\n')
    wu.cmd_back()
    kept = [f for f in os.listdir(wu.WORK) if f.startswith('unfinished-')]
    check('small: back restores source, programs and patches', wu.checkout_tree() == before and wu.git('rev-parse', 'HEAD').strip() == old
          and open(os.path.join(wu.BIN, 'WebKit2.dll')).read() == 'built old', f'and keeps the unfinished fix: {len(kept)} file')
    wu.cmd_switch()
    put('Source/new.cpp', 'ours new, fixed\n')
    put('Source/c.cpp', 'theirs c, fixed\n')
    check('small: a fix outside every patch needs a name', refused(wu.cmd_finish) and wu.base() == old, 'finish refused')
    st = wu.load('switched.json')
    into = wu.rewrite(st['new'], [q[0] for q in st['patches']], st['commits'], wu.checkout_tree(), '0001')
    check('small: or goes into the patch it belongs to', refused(wu.cmd_finish, '0009') and into[0][-1].startswith('0002-') and not into[3] and into[1][-1] == wu.checkout_tree()
          and sorted(into[2][0]) == ['Source/c.cpp', 'Source/new.cpp'] and wu.entry(into[1][0], 'Source/c.cpp') == wu.entry(wu.checkout_tree(), 'Source/c.cpp'), 'c.cpp in 0001, no third patch')
    wu.cmd_finish('c-fix')
    names = [os.path.basename(p) for p in wu.patch_files()]
    result = wu.tree(wu.series(new, wu.patch_files())[-1])
    check('small: finish writes patches that give what was built', result == wu.checkout_tree() and names[-1] == '0003-c-fix.patch' and wu.base() == new, ', '.join(names))
    check('small: the README names the new commit', new in open(os.path.join(work, 'README.md')).read(), '')
    for k, v in saved.items():
        setattr(wu, k, v)


work = tempfile.mkdtemp(prefix='webkit-update-test-')
try:
    small(os.path.join(work, 'small'))
    if 'small' in sys.argv[1:]:
        raise KeyboardInterrupt
    before = wu.checkout_tree()
    old = wu.git('rev-parse', OLD).strip()
    was, now = patches_at('v0.12.0', os.path.join(work, 'was')), patches_at('v0.13.0', os.path.join(work, 'now'))
    now_chain = wu.series(NEW, now)
    shipped = wu.tree(now_chain[-1])

    t = time.time()
    solve = os.path.join(work, 'resolve')
    r = wu.fit(old, NEW, was, solve)
    counts = {k: [p[0][:4] for p in r['patches'] if p[1] == k] for k in ('as is', 'merged', 'CONFLICT', 'waiting')}
    check('the old patches are sorted by how they fit', sum(map(len, counts.values())) == 25, ', '.join(f'{len(v)} {k}' for k, v in counts.items()) + f', {time.time() - t:.0f} s')
    marks = [os.path.join(d, n) for d, _, fs in os.walk(solve) for n in fs]
    stuck = sorted({f for p in r['patches'] for f in p[2]})
    check('every conflict is written out to be solved', len({os.path.basename(m) for m in marks}) == len({os.path.basename(f) for f in stuck}) and (not stuck) == r['ready'], f'{len(stuck)} files: ' + ', '.join(map(os.path.basename, stuck)))

    # Solve each conflict the way it was solved for 0.13.0, then fit again.
    by_name = {os.path.basename(f): c for f, c in zip(now, now_chain)}
    for name, how, files in r['patches']:
        for f in files:
            e = wu.entry(by_name[name], f)
            to = os.path.join(solve, name[:-6], *f.split('/'))
            os.makedirs(os.path.dirname(to), exist_ok=True)
            with open(to if e else to + '.deleted', 'wb') as w:
                w.write(wu.git('cat-file', 'blob', e[1], raw=True) if e else b'')
    r = wu.fit(old, NEW, was, solve)
    check('with the solved files everything fits', r['ready'], ', '.join(f"{sum(1 for p in r['patches'] if p[1] == k)} {k}" for k in ('as is', 'merged', 'solved')))

    # The fixes that building needed: finish must sort them into the patches.
    left = wu.changed(r['tip'], shipped)
    names, trees, moved, extra = wu.rewrite(NEW, [p[0] for p in r['patches']], r['commits'], shipped, 'extra-fixes')
    out = os.path.join(work, 'out')
    os.makedirs(out)
    wu.write_patches(NEW, names, trees, out)
    again = wu.series(NEW, [os.path.join(out, n) for n in names])
    check('fixes made while building land in patches', wu.tree(again[-1]) == shipped, f'{len(left)} files differed from 0.13.0, {sum(map(len, moved.values()))} put into {len(moved)} patches, {len(extra)} into a new one')

    # Upstream's own work must survive: outside our patches the result is WebKit's new source.
    ours = {p for f in now for p in wu.changed(NEW, by_name[os.path.basename(f)])}
    check('nothing else differs from WebKit', set(wu.changed(NEW, again[-1])) == ours, f'{len(ours)} files changed by Crisp')
    check('the checkout was not touched', wu.checkout_tree() == before and wu.git('diff', '--cached', '--name-only').strip() == '', before[:9])
except KeyboardInterrupt:
    pass
finally:
    subprocess.run(['attrib', '-R', work + '\\*', '/S'], capture_output=True)
    shutil.rmtree(work, ignore_errors=True)
print(f'{sum(results)} of {len(results)} checks passed')
sys.exit(0 if all(results) else 1)
