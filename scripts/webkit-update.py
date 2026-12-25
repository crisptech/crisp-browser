# Moves Crisp to a newer WebKit, one step at a time, with a way back until the last step.
#
#   check              How far behind WebKit we are. Asks github.com only; about 1 MB, nothing is kept.
#   fetch [commit]     Downloads a newer WebKit commit (default: the newest). Prints what it cost.
#   fit [commit]       Merges patches\webkit onto that commit inside git's database. The checkout and
#                      the build are not touched. Lists the patches that need a hand.
#   switch             Moves the checkout to the merged result and keeps a copy of the built programs.
#                      Then build: powershell -File scripts\build-webkit.ps1 -AsIs
#   finish [-new name | -into 0023]
#                      Rewrites patches\webkit from the checkout (fixes made while building go into
#                      the last patch that touches the file; files no patch touches yet go into a new
#                      patch called name, or into the patch with that number), proves that the new
#                      patches give exactly this checkout, and records the new commit.
#   back               Returns the checkout, the patches and the built programs to where switch began.
#   status             Where the update stands.
#
# When fit reports a conflict it writes the file with conflict marks to
# third_party\webkit-update\<commit>\resolve\<patch>\<path>.conflict. Put the solved file next to it
# without ".conflict" (or an empty "<path>.deleted" when the patch no longer needs the file) and run
# fit again. A file the patch should change in a new place can be put there too.
import glob, json, os, re, shutil, subprocess, sys, tempfile, time, urllib.request

sys.stdout.reconfigure(encoding='utf-8', errors='replace')
REPO = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
WK = os.path.join(REPO, 'third_party', 'WebKit')
WORK = os.path.join(REPO, 'third_party', 'webkit-update')
PATCHES = os.path.join(REPO, 'patches', 'webkit')
BASE_FILE = os.path.join(PATCHES, 'BASE')
BIN = os.path.join(WK, 'WebKitBuild', 'Release', 'bin')
URL = 'https://github.com/WebKit/WebKit.git'
RAW = 'https://raw.githubusercontent.com/WebKit/WebKit'
LIBRARIES = ('vcpkg.json', 'vcpkg-configuration.json')
API = 'https://api.github.com/repos/WebKit/WebKit'
# Words that often stand in the title of a security fix. A guess: WebKit does not label them.
SECURITY = re.compile(r'\bIPC\b.*(valid|check)|valid(ate|ation).*(IPC|decod|bounds)|use[- ]after[- ]free|\bUAF\b|out[- ]of[- ]bounds|\bOOB\b'
                      r'|(integer|buffer|heap|stack)[- ](over|under)flow|type confusion|sandbox|harden|\bCVE\b|security|memory safety|bounds check|uninitiali[sz]ed|race condition|dangling', re.I)


def git(*args, index=None, ok=(0,), raw=False, stdin=None):
    env = dict(os.environ, GIT_AUTHOR_NAME='webkit-update', GIT_AUTHOR_EMAIL='none', GIT_COMMITTER_NAME='webkit-update',
               GIT_COMMITTER_EMAIL='none', GIT_AUTHOR_DATE='2000-01-01T00:00:00Z', GIT_COMMITTER_DATE='2000-01-01T00:00:00Z')
    if index:
        env['GIT_INDEX_FILE'] = index
    r = subprocess.run(['git', '-C', WK, *args], env=env, input=stdin, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    if ok is not None and r.returncode not in ok:
        raise SystemExit(f'git {" ".join(args)[:200]} failed ({r.returncode}): {r.stderr.decode(errors="replace")[:800]}')
    out = r.stdout if raw else r.stdout.decode('utf-8', errors='replace')
    return out if ok == (0,) else (r.returncode, out)


def load(name, default=None):
    p = os.path.join(WORK, name)
    return json.load(open(p, encoding='utf-8')) if os.path.exists(p) else default


def save(name, data):
    os.makedirs(WORK, exist_ok=True)
    tmp = os.path.join(WORK, name + '.new')
    with open(tmp, 'w', encoding='utf-8') as f:
        json.dump(data, f, indent=1)
    os.replace(tmp, os.path.join(WORK, name))


def base():
    return open(BASE_FILE, encoding='ascii').read().split()[0]


def date_of(commit):
    return git('log', '-1', '--format=%cs', commit).strip()


def patch_files():
    return sorted(glob.glob(os.path.join(PATCHES, '*.patch')))


TESTS = {'LayoutTests', 'PerformanceTests', 'JSTests', 'ManualTests', 'Websites'}


class Index:
    """A private copy of git's index, so the real one stays as it is."""
    def __init__(self, copy=False):
        self.dir = tempfile.mkdtemp(prefix='webkit-update-')
        self.path = os.path.join(self.dir, 'index')
        if copy:
            # With its date: git looks twice at files written in the same second as the index, and a
            # copy that looks newer would hide an edit that keeps the file's size.
            shutil.copy2(os.path.join(WK, '.git', 'index'), self.path)

    def __enter__(self):
        return self

    def __exit__(self, *_):
        shutil.rmtree(self.dir, ignore_errors=True)

    def git(self, *args, **k):
        return git('-c', 'index.skipHash=true', *args, index=self.path, **k)

    # Trees without WebKit's tests, which are 85% of its files and in no patch. tree() puts them back.
    def read(self, t):
        rows = git('ls-tree', '-z', t).split('\0')[:-1]
        self.tests = [x for x in rows if x.split('\t')[1] in TESTS]
        self.git('read-tree', mktree([x for x in rows if x not in self.tests]))

    def tree(self):
        return mktree(git('ls-tree', '-z', self.git('write-tree').strip()).split('\0')[:-1] + self.tests)


def mktree(rows):
    return git('mktree', '-z', stdin=''.join(x + '\0' for x in rows).encode()).strip()


def commit(tree, parent, title):
    return git('commit-tree', tree, '-p', parent, '-m', title).strip()


def tree(c):
    return git('rev-parse', c + '^{tree}').strip()


def series(start, files):
    """The patches as a chain of commits on start."""
    chain = []
    with Index() as ix:
        ix.read(start)
        for f in files:
            ix.git('apply', '--cached', f)
            chain.append(commit(ix.tree(), chain[-1] if chain else start, os.path.basename(f)))
    return chain


def changed(a, b):
    return [p for p in git('diff', '--name-only', '--no-renames', '-z', a, b).split('\0') if p]


def with_files(start_tree, put, drop=()):
    """start_tree with some files replaced: put maps a path to (mode, blob)."""
    if not put and not drop:
        return start_tree
    with Index() as ix:
        ix.read(start_tree)
        for p in drop:
            ix.git('update-index', '--force-remove', '--', p)
        for p, (mode, blob) in put.items():
            ix.git('update-index', '--add', '--cacheinfo', f'{mode},{blob},{p}')
        return ix.tree()


def entry(t, path):
    out = git('ls-tree', '-z', t, '--', path)
    return (out.split()[0], out.split()[2]) if out else None


def checkout_tree():
    """The tree of the files on disk: HEAD plus every change and new source file."""
    with Index(copy=True) as ix:
        names = set(ix.git('diff', '--name-only', '-z', 'HEAD').split('\0'))
        names |= set(ix.git('ls-files', '--others', '--exclude-standard', '-z', '--', 'Source', 'Tools', 'WebKitLibraries').split('\0'))
        names.discard('')
        if names:
            ix.git('add', '-A', '--pathspec-from-file=-', '--pathspec-file-nul', stdin='\0'.join(sorted(names)).encode())
        return ix.git('write-tree').strip()


def move_checkout(old_tree, new_commit, new_tree):
    """Changes only the files that differ, so the next build recompiles only what it must."""
    head = git('rev-parse', 'HEAD').strip()
    files = changed(head, old_tree)
    if files:
        git('add', '-A', '--pathspec-from-file=-', '--pathspec-file-nul', stdin='\0'.join(files).encode())
    # A file edited and put back has a new date, and read-tree takes that for a change (exit code 1: some differ).
    git('update-index', '-q', '--refresh', ok=(0, 1))
    git('read-tree', '-m', '-u', old_tree, new_tree)
    git('update-ref', '--no-deref', 'HEAD', new_commit)
    git('reset', '-q')
    if checkout_tree() != new_tree:
        raise SystemExit('the checkout does not match the expected result: run back')


def ask(path):
    r = urllib.request.Request(API + path, headers={'User-Agent': 'webkit-update', 'Accept': 'application/vnd.github+json'})
    with urllib.request.urlopen(r, timeout=60) as f:
        body = f.read()
    return json.loads(body), len(body)


def newest():
    return git('ls-remote', URL, 'refs/heads/main').split()[0]


def cmd_check():
    old, new = base(), newest()
    days = (time.time() - int(git('log', '-1', '--format=%ct', old))) / 86400
    report = {'checked': time.strftime('%Y-%m-%d'), 'base': old, 'baseDate': date_of(old), 'newest': new, 'daysOld': round(days, 1), 'commits': 0, 'likelySecurity': [], 'librariesChanged': False}
    size = 0
    if new != old:
        page, seen = 1, 0
        while True:
            d, n = ask(f'/compare/{old}...{new}?per_page=100&page={page}')
            size += n
            for c in d['commits']:
                title = c['commit']['message'].split('\n')[0]
                if SECURITY.search(title):
                    report['likelySecurity'].append(f"{c['sha'][:9]} {title}")
            seen += len(d['commits'])
            report['commits'] = d['ahead_by']
            page += 1
            if not d['commits'] or seen >= d['ahead_by'] or page > 30:
                break
        for f in LIBRARIES:
            with urllib.request.urlopen(urllib.request.Request(f'{RAW}/{new}/{f}', headers={'User-Agent': 'webkit-update'}), timeout=60) as r:
                report['librariesChanged'] |= r.read() != git('cat-file', 'blob', f'{old}:{f}', raw=True)
    save('check.json', report)
    print(f"Crisp's WebKit:  {old[:9]} of {report['baseDate']}, {days:.1f} days old")
    print(f"newest WebKit:   {new[:9]}, {report['commits']} commits ahead ({size / 1e6:.1f} MB asked of github.com)")
    print('libraries (curl, LibreSSL and others): ' + ('newer versions, the update downloads and builds them' if report['librariesChanged'] else 'unchanged'))
    print(f"titles that look like security fixes (a guess by keywords): {len(report['likelySecurity'])}")
    for t in report['likelySecurity']:
        print('  ' + t[:150])
    print('verdict: ' + ('up to date' if not report['commits'] else 'update now' if days > 14 or report['likelySecurity'] else 'can wait'))


def git_size():
    d = os.path.join(WK, '.git', 'objects')
    return sum(os.path.getsize(os.path.join(r, f)) for r, _, fs in os.walk(d) for f in fs)


def cmd_fetch(target=None):
    target = target or newest()
    before, t = git_size(), time.time()
    git('fetch', '--depth', '1', '--no-tags', 'origin', target)
    full = git('rev-parse', 'FETCH_HEAD').strip()
    git('update-ref', 'refs/crisp/next', full)
    save('fetched.json', {'commit': full})
    print(f'fetched {full[:9]} of {date_of(full)}: {(git_size() - before) / 1e6:.1f} MB on disk in {time.time() - t:.0f} s')
    print('the contents of the files that changed are fetched by fit (a few) and switch (the rest)')


def cmd_fit(target=None):
    if load('switched.json'):
        raise SystemExit('an update is under way: finish it or go back first')
    old = base()
    new = git('rev-parse', (target or load('fetched.json', {}).get('commit') or 'refs/crisp/next') + '^{commit}').strip()
    result = fit(old, new, patch_files(), os.path.join(WORK, new[:9], 'resolve'))
    for name, how, files in result['patches']:
        print(f"{how:<9} {name}" + (f"  {', '.join(files)}" if files else ''))
    counts = {k: sum(1 for p in result['patches'] if p[1] == k) for k in ('as is', 'merged', 'solved', 'CONFLICT', 'waiting')}
    print(', '.join(f'{v} {k}' for k, v in counts.items() if v))
    print('ready: run switch' if result['ready'] else f"solve the conflicts in {os.path.relpath(os.path.join(WORK, new[:9], 'resolve'), REPO)} and run fit again")
    save('fit.json', result)
    return 0 if result['ready'] else 1


def fit(old, new, files, solve_dir):
    chain = series(old, files)
    tip, stuck, out, commits = new, set(), [], []
    ix = Index()
    ix_at = None  # the commit the private index holds
    for f, c in zip(files, chain):
        name = os.path.basename(f)
        prev = git('rev-parse', c + '^').strip()
        touched = set(changed(prev, c))
        if ix_at != tip:
            ix.read(tip)
        clean = ix.git('apply', '--cached', f, ok=None)[0] == 0
        t = with_index = ix.tree() if clean else None
        how, bad = 'as is', []
        if not clean:
            code, text = git('merge-tree', '--write-tree', '--name-only', '-z', '--merge-base', prev, tip, c, ok=(0, 1))
            parts = text.split('\0')
            t, how = parts[0], 'merged'
            if code == 1:
                bad = list(dict.fromkeys(parts[1:parts.index('', 1)]))
        # Files solved by hand, and files the patch should change in another place.
        here = os.path.join(solve_dir, name[:-6])
        put, drop = {}, []
        for d, _, names in os.walk(here):
            for n in names:
                full = os.path.join(d, n)
                rel = os.path.relpath(full, here).replace('\\', '/')
                if rel.endswith('.deleted'):
                    drop.append(rel[:-8])
                elif not rel.endswith('.conflict'):
                    old_entry = entry(tip, rel) or entry(c, rel)
                    put[rel] = (old_entry[0] if old_entry else '100644', git('hash-object', '-w', '--no-filters', full).strip())
        left = [p for p in bad if p not in put and p not in drop]
        for p in left:
            # The marks go to a file to solve; the series goes on with WebKit's own version.
            e = entry(t, p)
            to = os.path.join(here, *p.split('/')) + '.conflict'
            os.makedirs(os.path.dirname(to), exist_ok=True)
            with open(to, 'wb') as w:
                w.write(git('cat-file', 'blob', e[1], raw=True) if e else b'')
            theirs = entry(tip, p)
            if theirs:
                put[p] = theirs
            else:
                drop.append(p)
        if put or drop:
            t = with_files(t, put, [p for p in drop if entry(t, p)])
        if left:
            how = 'waiting' if set(left) <= stuck else 'CONFLICT'
            stuck |= set(left)
        elif put or drop:
            how = 'solved'
        out.append([name, how, sorted(left)])
        tip = commit(t, tip, name)
        commits.append(tip)
        ix_at = tip if clean and t == with_index else None
    ix.__exit__()
    ready = not any(p[1] in ('CONFLICT', 'waiting') for p in out)
    git('update-ref', 'refs/crisp/fit', tip)
    git('update-ref', 'refs/crisp/old', chain[-1])
    return {'old': old, 'new': new, 'oldTip': chain[-1], 'commits': commits, 'tip': tip, 'patches': out, 'ready': ready,
            'libraries': sorted(set(changed(old, new)) & set(LIBRARIES))}


def cmd_switch():
    f = load('fit.json')
    if load('switched.json') or not f or not f['ready'] or f['old'] != base():
        raise SystemExit('nothing to switch to: run fit first (or an update is already under way)')
    if checkout_tree() != tree(f['oldTip']):
        raise SystemExit('the checkout has changes that are in no patch: turn them into a patch or undo them first')
    keep = os.path.join(WORK, 'before')
    shutil.rmtree(keep, ignore_errors=True)
    shutil.copytree(PATCHES, os.path.join(keep, 'patches'))
    shutil.copytree(BIN, os.path.join(keep, 'bin'), ignore=shutil.ignore_patterns('*.pdb', '*.ilk', '*.lib', '*.exp'))
    git('update-ref', 'refs/crisp/base-' + date_of(f['old']), f['old'])
    save('switched.json', f)
    t = time.time()
    move_checkout(tree(f['oldTip']), f['new'], tree(f['tip']))
    print(f"the checkout is now {f['new'][:9]} of {date_of(f['new'])} with {len(f['patches'])} patches ({len(changed(f['oldTip'], f['tip']))} files changed, {time.time() - t:.0f} s)")
    if f['libraries']:
        print("WebKit's list of libraries changed (" + ', '.join(f['libraries']) + '): the build will download and build new versions')
    print(r'next: powershell -File scripts\build-webkit.ps1 -AsIs')


def rewrite(new, names, commits, final_tree, new_name=None):
    """Splits final_tree into one tree per patch: a fix goes to the last patch that touches its file."""
    trees = [tree(c) for c in commits]
    steps = [set(changed(a, b)) for a, b in zip([new] + trees[:-1], trees)]
    extra, moved = [], {}
    for p in changed(trees[-1], final_tree):
        k = max((i for i, s in enumerate(steps) if p in s), default=None)
        if k is None:
            extra.append(p)
        else:
            moved.setdefault(k, []).append(p)
    if extra and re.fullmatch(r'\d{4}', new_name or ''):
        k = next((i for i, n in enumerate(names) if n.startswith(new_name + '-')), None)
        if k is None:
            raise SystemExit(f'there is no patch {new_name}')
        moved.setdefault(k, []).extend(extra)
        extra = []
    if extra and not new_name:
        raise SystemExit('these files are in no patch yet; name a new one (finish -new win-build-fixes) or the one they belong to (finish -into 0023):\n  ' + '\n  '.join(extra))
    put, drop = {}, []
    for k in range(len(trees)):
        for p in moved.get(k, []):
            e = entry(final_tree, p)
            if e:
                put[p] = e
            else:
                drop.append(p)
        if put or drop:
            trees[k] = with_files(trees[k], put, [p for p in drop if entry(trees[k], p)])
    names = list(names)
    if extra:
        names.append(f'{int(names[-1][:4]) + 1:04d}-{new_name}.patch')
        trees.append(final_tree)
    return names, trees, moved, extra


def write_patches(new, names, trees, to):
    for prev, t, name in zip([new] + trees[:-1], trees, names):
        git('diff', '--no-renames', '--no-ext-diff', '--output=' + os.path.join(to, name), prev, t)
    if tree(series(new, [os.path.join(to, n) for n in names])[-1]) != trees[-1]:
        raise SystemExit('the new patches do not give the tested source: nothing was replaced')


def cmd_finish(new_name=None):
    s = load('switched.json')
    if not s:
        raise SystemExit('no update under way')
    final = checkout_tree()
    names, trees, moved, extra = rewrite(s['new'], [p[0] for p in s['patches']], s['commits'], final, new_name)
    fresh = os.path.join(WORK, 'patches-new')
    shutil.rmtree(fresh, ignore_errors=True)
    os.makedirs(fresh)
    write_patches(s['new'], names, trees, fresh)
    kept = 0
    for n in names:
        a, b = os.path.join(fresh, n), os.path.join(PATCHES, n)
        body = lambda f: [l for l in open(f, 'rb').read().splitlines() if not l.startswith((b'index ', b'@@'))]
        # A patch that only moved is left alone when its old text still gives the same result.
        kept += os.path.exists(b) and body(a) == body(b)
    for n in names:
        shutil.copyfile(os.path.join(fresh, n), os.path.join(PATCHES, n))
    old, new = s['old'], s['new']
    with open(BASE_FILE, 'w', encoding='ascii', newline='\n') as f:
        f.write(f'{new} {date_of(new)}\n')
    readme = os.path.join(REPO, 'README.md')
    text = open(readme, encoding='utf-8', newline='').read()
    text = text.replace(f'WebKit.git {old}', f'WebKit.git {new}').replace(f'WebKit commit {old[:9]} ({date_of(old)}) only', f'WebKit commit {new[:9]} ({date_of(new)}) only')
    open(readme, 'w', encoding='utf-8', newline='').write(text)
    os.replace(os.path.join(WORK, 'switched.json'), os.path.join(WORK, 'finished.json'))
    print(f'{len(names)} patches written for {new[:9]} of {date_of(new)}; {kept} have the same content as before')
    for k, files in sorted(moved.items()):
        print(f'  fixed in {names[k]}: {", ".join(files)}')
    if extra:
        print(f'  new {names[-1]}: {", ".join(extra)}')
    print('proven: the new commit plus these patches is exactly the source that was built')


def cmd_back():
    s = load('switched.json')
    if not s:
        raise SystemExit('no update under way')
    keep = os.path.join(WORK, 'before')
    now = checkout_tree()
    if now != tree(s['tip']):
        # Fixes made by hand since the switch: kept as a patch, never thrown away.
        out = os.path.join(WORK, f"unfinished-{s['new'][:9]}-{time.strftime('%H%M%S')}.patch")
        git('diff', '--output=' + out, tree(s['tip']), now)
        print('your fixes since the switch are in ' + os.path.relpath(out, REPO))
    move_checkout(now, s['old'], tree(s['oldTip']))
    shutil.copytree(os.path.join(keep, 'bin'), BIN, dirs_exist_ok=True)
    os.remove(os.path.join(WORK, 'switched.json'))
    print(f"back on {s['old'][:9]} of {date_of(s['old'])}, with the programs built from it")


def cmd_status():
    s, f = load('switched.json'), load('fit.json')
    print(f'recorded: {base()[:9]} of {date_of(base())}, {len(patch_files())} patches')
    if s:
        print(f"under way: {s['new'][:9]} of {date_of(s['new'])}; checkout " + ('has fixes that finish will put into patches' if checkout_tree() != tree(s['tip']) else 'is as merged'))
    elif f and f['old'] == base():
        print(f"fit tried for {f['new'][:9]}: " + ('ready to switch' if f['ready'] else 'conflicts to solve'))


if __name__ == '__main__':
    a = sys.argv[1:]
    commands = {'check': cmd_check, 'fetch': cmd_fetch, 'fit': cmd_fit, 'switch': cmd_switch, 'finish': cmd_finish, 'back': cmd_back, 'status': cmd_status}
    if not a or a[0] not in commands:
        raise SystemExit('usage: python scripts/webkit-update.py ' + ' | '.join(commands))
    rest = [x for x in a[1:] if x not in ('-new', '-into')]
    sys.exit(commands[a[0]](*rest) or 0)
