# Builds the two lists of sites that Crisp checks on the PC itself, so no one is told which sites are visited:
#
#   crisp-dangerous.bin  sites known for phishing, malware and scams. From HaGeZi's Threat Intelligence Feeds
#                        (https://github.com/hagezi/dns-blocklists, GPL-3.0). Crisp warns before it opens one.
#   crisp-known.bin      the million sites most other sites link to. From the Majestic Million
#                        (https://majestic.com/reports/majestic-million, CC BY 3.0). A page that asks for a
#                        password and is not on it gets a note.
#
#   python scripts\site-lists.py fetch [known]  downloads the first list (about 16 MB); with "known" also the
#                                               second (about 80 MB), which hardly changes
#   python scripts\site-lists.py build          writes both files to third_party\sites and checks them
#   python scripts\site-lists.py info           what the files hold
#   python scripts\site-lists.py test-list KIND OUT NAME...   a small list for the test scripts (KIND: dangerous
#                                               or known; "*.name" marks a host whose subdomains are strangers)
#
# "build" needs the WebKit build: its libpsl knows the endings under which anyone can get a site (co.uk,
# github.io, weebly.com).
#
# The file (little endian):
#   0  8 bytes  "CRISPSIT"
#   8  u32      format, 1
#  12  u32      1: dangerous sites, 2: well-known sites
#  16  u64      when the source was made (seconds since 1970)
#  24  u64      names in the list
#  32  u32      bytes kept of each hash after its first two (N)
#  36  u32      0
#  40  u32[65537]  where the names whose hash starts with these two bytes begin
#      N bytes each, sorted within each start: the next bytes of the hash
# The hash is SHA-256 of the name in lower case. A list of dangerous sites keeps 6 bytes in all, one of
# well-known sites 8: there a chance match would hide a warning, and names can be tried out in advance.
import csv, ctypes, datetime, email.utils, hashlib, json, os, re, struct, sys, time, urllib.request

REPO = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
WORK = os.path.join(REPO, 'third_party', 'sites')
BIN = os.path.join(REPO, 'third_party', 'WebKit', 'WebKitBuild', 'Release', 'vcpkg_installed', 'x64-windows-webkit', 'bin')
KINDS = {'dangerous': (1, 4), 'known': (2, 6)}
SOURCES = {'dangerous': 'hagezi-tif.txt', 'known': 'majestic.csv'}
FEED = 'hagezi/dns-blocklists', 'wildcard/tif-onlydomains.txt'
MAJESTIC = 'https://downloads.majestic.com/majestic_million.csv'
sys.stdout.reconfigure(encoding='utf-8', errors='replace')


def get(url, limit):
    with urllib.request.urlopen(urllib.request.Request(url, headers={'User-Agent': 'crisp-site-lists'}), timeout=60) as r:
        data = r.read(limit + 1)
        if len(data) > limit:
            sys.exit(f'{url} is larger than {limit} bytes')
        return data, r.headers


def keep(name, data):
    os.makedirs(WORK, exist_ok=True)
    with open(os.path.join(WORK, name + '.new'), 'wb') as f:
        f.write(data)
    os.replace(os.path.join(WORK, name + '.new'), os.path.join(WORK, name))
    print(f'{name}: {len(data) / 1e6:.1f} MB')


def fetch(known):
    repo, path = FEED
    # The commit is kept: the notices in the zip point to the exact source of the list, as the GPL asks.
    commit = json.loads(get(f'https://api.github.com/repos/{repo}/commits?path={path}&per_page=1', 10**6)[0])[0]['sha']
    keep(SOURCES['dangerous'], get(f'https://raw.githubusercontent.com/{repo}/{commit}/{path}', 40 * 10**6)[0])
    keep('hagezi-commit.txt', commit.encode())
    if known:
        data, headers = get(MAJESTIC, 200 * 10**6)
        keep(SOURCES['known'], data)
        keep('majestic-date.txt', str(int(email.utils.parsedate_to_datetime(headers['Last-Modified']).timestamp())).encode())


def digest(name):
    return hashlib.sha256(name.encode()).digest()


def write(path, kind, names, made):
    number, more = KINDS[kind]
    hashes = sorted({digest(n)[:2 + more] for n in names})
    index, at = [], 0
    for start in range(65537):
        while at < len(hashes) and int.from_bytes(hashes[at][:2], 'big') < start:
            at += 1
        index.append(at)
    data = b'CRISPSIT' + struct.pack('<IIQQII', 1, number, made, len(hashes), more, 0) + struct.pack('<65537I', *index) + b''.join(h[2:] for h in hashes)
    with open(path + '.new', 'wb') as f:
        f.write(data)
    os.replace(path + '.new', path)
    return len(hashes), len(data)


class Reader:
    """Reads a list the way crates\\crisp-shell\\src\\sites.rs does."""
    def __init__(self, path):
        with open(path, 'rb') as f:
            self.data = f.read()
        magic, version, self.kind, self.made, self.count, self.more, _ = struct.unpack_from('<8sIIQQII', self.data)
        assert magic == b'CRISPSIT' and version == 1

    def has(self, name):
        h = digest(name)
        a, b = struct.unpack_from('<2I', self.data, 40 + 4 * int.from_bytes(h[:2], 'big'))
        base = 40 + 4 * 65537
        part = self.data[base + a * self.more:base + b * self.more]
        want = h[2:2 + self.more]
        return any(part[i:i + self.more] == want for i in range(0, len(part), self.more))


def parents(host):
    """The host, then each domain above it, down to two labels."""
    while '.' in host:
        yield host
        host = host.split('.', 1)[1]


def is_dangerous(r, host):
    return any(r.has(p) for p in parents(host))


def is_known(r, host):
    for p in parents(host):
        if p != host and host != 'www.' + p and r.has('*.' + p):
            return False
        if r.has(p):
            return True
    return False


def dangerous_source(path):
    text = open(path, encoding='utf-8').read()
    modified = re.search(r'^# Last modified: (.+) UTC', text, re.M)[1]
    made = datetime.datetime.strptime(modified, '%d %b %Y %H:%M').replace(tzinfo=datetime.timezone.utc)
    names = [n for n in (l.strip().lower() for l in text.splitlines()) if n and n[0] != '#']
    said = int(re.search(r'^# Number of entries: (\d+)', text, re.M)[1])
    if said != len(names) or said < 100_000 or not all(re.fullmatch(r'[a-z0-9_-]+(\.[a-z0-9_-]+)+', n) for n in names):
        sys.exit(f'{path} does not look right: it says {said} names and has {len(names)}')
    return names, int(made.timestamp())


def suffixes():
    os.add_dll_directory(BIN)
    psl = ctypes.CDLL(os.path.join(BIN, 'psl-5.dll'))
    psl.psl_builtin.restype = ctypes.c_void_p
    psl.psl_is_public_suffix.argtypes = [ctypes.c_void_p, ctypes.c_char_p]
    data = psl.psl_builtin()
    if not data:
        sys.exit('libpsl has no built-in list')
    return lambda name: psl.psl_is_public_suffix(data, name.encode()) != 0


def known_source(path):
    shared = suffixes()
    names = []
    with open(path, encoding='utf-8', newline='') as f:
        for row in csv.DictReader(f):
            name = row['Domain'].lower()
            names.append(name)
            if shared(name):
                names.append('*.' + name)
    if len(names) < 900_000:
        sys.exit(f'{path} has only {len(names)} names')
    return names, int(open(os.path.join(WORK, 'majestic-date.txt')).read())


def build():
    for kind, source in (('dangerous', dangerous_source), ('known', known_source)):
        names, made = source(os.path.join(WORK, SOURCES[kind]))
        out = os.path.join(WORK, f'crisp-{kind}.bin')
        count, size = write(out, kind, names, made)
        r = Reader(out)
        step = max(1, len(names) // 20_000)
        missed = sum(not r.has(n) for n in names[::step])
        wrong = sum(r.has(f'not-listed-{i}.example') for i in range(20_000))
        if missed or wrong:
            sys.exit(f'{out} is wrong: {missed} names missed, {wrong} found that are not in it')
        print(f'crisp-{kind}.bin: {count:,} names, {size / 1e6:.1f} MB, source of {time.strftime("%Y-%m-%d %H:%M", time.gmtime(made))} UTC')


def main(args):
    if args[:1] == ['fetch']:
        fetch('known' in args)
    elif args == ['build']:
        build()
    elif args == ['info']:
        for kind in KINDS:
            r = Reader(os.path.join(WORK, f'crisp-{kind}.bin'))
            print(f'{kind}: {r.count:,} names, {len(r.data):,} bytes, {time.strftime("%Y-%m-%d %H:%M", time.gmtime(r.made))} UTC')
    elif args[:1] == ['test-list'] and len(args) > 3 and args[1] in KINDS:
        write(args[2], args[1], args[3:], int(time.time()))
    else:
        sys.exit(__doc__ or 'usage: site-lists.py fetch [known] | build | info | test-list KIND OUT NAME...')


if __name__ == '__main__':
    main(sys.argv[1:])
