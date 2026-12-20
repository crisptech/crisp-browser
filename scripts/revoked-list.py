# Builds Crisp's list of revoked certificates (crisp-revoked.bin), which the browser checks on the
# PC itself, so no one is told which sites are visited.
#
#   python scripts\revoked-list.py fetch    downloads the index of certificate companies, their
#                                           certificates and their revocation lists (about 450 MB,
#                                           30 minutes). Google's lists are left out: nothing is
#                                           ever asked of a Google server. Stops at 1 GB.
#   python scripts\revoked-list.py build    checks every list's signature against the company's own
#                                           certificate and writes third_party\revoked\crisp-revoked.bin
#   python scripts\revoked-list.py info     what the file holds
#   python scripts\revoked-list.py test-list OUT HOST...   a small list that holds only the
#                                           certificates these hosts send now (for the test scripts)
#
# Source: the Common CA Database (ccadb.org), which every certificate company must keep current.
# Used: the companies' TLS certificates that Windows trusts, not expired and not revoked.
# Needs: pip install cryptography numpy
#
# The file (little endian):
#   0  8 bytes  "CRISPREV"
#   8  u32      format, 1
#  12  u32      hash bits kept (B)
#  16  u64      when the lists were fetched (seconds since 1970)
#  24  u64      certificates in the main set
#  32  u32      compromised companies' certificates in the second set
#  36  u32      bucket bits (K)
#  40  u32      Rice parameter (S)
#  44  u32      bytes of the bit stream
#  48  u32[2^K + 1]  where each bucket starts in the bit stream, in bits
#      u64[n]        the second set: full 64-bit hashes, sorted
#      bytes         the bit stream
# A certificate's hash is the first 8 bytes (big endian) of
# SHA-256(SHA-256(the issuer's public key as SubjectPublicKeyInfo) + serial number, big endian
# without leading zeros). The top B bits are kept, sorted and stored as gaps inside each of the 2^K
# buckets: gap >> S as that many 0 bits and a 1, then S low bits, lowest bit first.
# The second set holds only certificates of certificate companies revoked because a key was stolen.
import collections, concurrent.futures, csv, datetime, glob, hashlib, json, os, re, struct, subprocess, sys, threading, time
import urllib.parse, urllib.request

REPO = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
WORK = os.path.join(REPO, 'third_party', 'revoked')
LISTS = os.path.join(WORK, 'lists')
OUT = os.path.join(WORK, 'crisp-revoked.bin')
CCADB = 'https://ccadb.my.salesforce-sites.com/ccadb/'
LIMIT = 10**9
AGENT = {'User-Agent': 'crisp-revoked-list'}
FALSE_ALARM_BITS = 24  # at most 1 in 2^24 good certificates is taken for a revoked one
csv.field_size_limit(10**8)
sys.stdout.reconfigure(encoding='utf-8', errors='replace')


def is_google(text):
    return re.search(r'goog|gstatic|gvt\d|appspot|1e100', text.lower()) is not None


def read_csv(path):
    with open(path, encoding='utf-8-sig', newline='') as f:
        return list(csv.DictReader(f))


def companies():
    """The index rows to use: TLS certificates of companies Windows trusts, in date, not revoked."""
    today = datetime.datetime.now(datetime.timezone.utc).strftime('%Y.%m.%d')
    return [r for r in read_csv(os.path.join(WORK, 'index.csv'))
            if r['TLS Capable'] == 'True' and r['Revocation Status'] in ('', 'Not Revoked')
            and r['Microsoft Status'] in ('Trusted', 'Included', 'NotBefore') and r['Valid To (GMT)'] >= today]


def addresses(row):
    """The list addresses a company gives for one of its certificates."""
    found = [row['Full CRL Issued By This CA'].strip()]
    array = row['JSON Array of Partitioned CRLs'].strip()
    try:
        found += json.loads(array) if array else []
    except ValueError:
        found += re.findall(r'https?://[^"\s,\]]+', array)
    return [u.strip() for u in found if u and u.strip().lower().startswith('http')]


def wanted():
    """{address: [certificate fingerprints that name it]}, and how many Google addresses were left out."""
    urls, left_out = {}, set()
    for r in companies():
        for u in addresses(r):
            if is_google(urllib.parse.urlparse(u).hostname or '') or 'google' in r['CA Owner'].lower():
                left_out.add(u)
            else:
                urls.setdefault(u, []).append(r['SHA-256 Fingerprint'])
    return urls, len(left_out)


def file_for(url):
    return os.path.join(LISTS, hashlib.sha256(url.encode()).hexdigest()[:24] + '.crl')


class NoGoogle(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, req, fp, code, msg, headers, new):
        if is_google(urllib.parse.urlparse(new).hostname or ''):
            raise OSError('redirect to Google refused')
        return super().redirect_request(req, fp, code, msg, headers, new)


def fetch():
    opener = urllib.request.build_opener(NoGoogle)
    lock = threading.Lock()
    total = [0]

    def get(url, path, timeout=30):
        data = bytearray()
        with opener.open(urllib.request.Request(url, headers=AGENT), timeout=timeout) as r:
            while chunk := r.read(65536):
                with lock:
                    total[0] += len(chunk)
                    if total[0] > LIMIT:
                        raise SystemExit('stopped: more than 1 GB')
                data += chunk
        with open(path + '.part', 'wb') as f:
            f.write(data)
        os.replace(path + '.part', path)

    os.makedirs(LISTS, exist_ok=True)
    started = int(time.time())
    get(CCADB + 'AllCertificateRecordsCSVFormatv4', os.path.join(WORK, 'index.csv'), 120)
    for decade in (1990, 2000, 2010, 2020):
        get(f'{CCADB}AllCertificatePEMsCSVFormat?NotBeforeDecade={decade}', os.path.join(WORK, f'certificates-{decade}.csv'), 120)
    urls, left_out = wanted()
    print(f'{len(urls):,} lists to fetch, {left_out:,} Google lists left out', flush=True)

    def one(url):
        error = ''
        for attempt in range(2):
            try:
                return get(url, file_for(url))
            except OSError as e:
                error = str(e)
                time.sleep(1)
            except Exception as e:
                return str(e)
        return error

    failed = {}
    with concurrent.futures.ThreadPoolExecutor(6) as pool:
        for i, (url, error) in enumerate(zip(urls, pool.map(one, urls)), 1):
            if error:
                failed[url] = error
            if i % 2000 == 0:
                print(f'{i:,}: {total[0] / 1e6:.0f} MB, {time.time() - started:.0f} s', flush=True)
    keep = {os.path.basename(file_for(u)) for u in urls}
    for name in os.listdir(LISTS):
        if name not in keep:
            os.remove(os.path.join(LISTS, name))
    with open(os.path.join(WORK, 'fetched.txt'), 'w') as f:
        f.write(str(started))
    print(f'{len(urls) - len(failed):,} lists, {total[0] / 1e6:.0f} MB, {time.time() - started:.0f} s; {len(failed)} failed (an older copy is used if there is one):')
    for url, error in failed.items():
        print('  ', url[:110], error[:80])


def serial_bytes(serial):
    return serial.to_bytes((serial.bit_length() + 7) // 8, 'big')


def key_hash(public_key):
    from cryptography.hazmat.primitives.serialization import Encoding, PublicFormat
    return hashlib.sha256(public_key.public_bytes(Encoding.DER, PublicFormat.SubjectPublicKeyInfo)).digest()


def certificate_hash(issuer_key_hash, serial):
    return int.from_bytes(hashlib.sha256(issuer_key_hash + serial_bytes(serial)).digest()[:8], 'big')


def encode(main, compromised, made):
    """The file's bytes for two lists of 64-bit hashes."""
    import numpy as np
    n = max(len(set(main)), 1)
    bits = min(FALSE_ALARM_BITS + max((n - 1).bit_length(), 0), 60)
    bucket_bits = min(max((n - 1).bit_length() - 8, 0), 16)
    rest = bits - bucket_bits
    values = np.unique(np.array(main, dtype=np.uint64) >> np.uint64(64 - bits))
    bucket = (values >> np.uint64(rest)).astype(np.int64)
    low = (values & np.uint64((1 << rest) - 1)).astype(np.int64)
    gaps = low.copy()
    same = bucket[1:] == bucket[:-1]
    gaps[1:][same] -= low[:-1][same]
    s = min(range(1, 40), key=lambda s: int((gaps >> s).sum()) + len(gaps) * (s + 1)) if len(gaps) else 1
    lengths = (gaps >> s) + 1 + s
    ends = np.cumsum(lengths)
    total = int(ends[-1]) if len(ends) else 0
    stream = np.zeros(total, dtype=np.uint8)
    starts = ends - lengths
    stop = starts + (gaps >> s)
    stream[stop] = 1
    for i in range(s):
        stream[stop + 1 + i] = (gaps >> i) & 1
    packed = np.packbits(stream, bitorder='little').tobytes()
    if total >= 1 << 32:
        raise SystemExit('the list is too large for this format')
    first = np.searchsorted(bucket, np.arange((1 << bucket_bits) + 1))
    index = np.append(starts, total)[first].astype('<u4').tobytes()
    second = np.unique(np.array(compromised, dtype=np.uint64)).astype('<u8')
    head = struct.pack('<8sIIQQIIII', b'CRISPREV', 1, bits, made, len(values), len(second), bucket_bits, s, len(packed))
    return head + index + second.tobytes() + packed


class Reader:
    def __init__(self, path):
        self.data = open(path, 'rb').read()
        magic, version, self.bits, self.made, self.count, self.second, self.bucket_bits, self.s, self.stream = struct.unpack_from('<8sIIQQIIII', self.data)
        if magic != b'CRISPREV' or version != 1:
            raise SystemExit('not a Crisp list of revoked certificates (format 1)')
        self.index = 48
        self.seconds = self.index + 4 * ((1 << self.bucket_bits) + 1)
        self.start = self.seconds + 8 * self.second
        if self.start + self.stream != len(self.data):
            raise SystemExit('the list is damaged')

    def has(self, h):
        value = h >> (64 - self.bits)
        rest = self.bits - self.bucket_bits
        at, end = struct.unpack_from('<II', self.data, self.index + 4 * (value >> rest))
        target, now = value & ((1 << rest) - 1), 0
        bit = lambda i: self.data[self.start + (i >> 3)] >> (i & 7) & 1
        while at < end:
            gap = 0
            while not bit(at):
                gap += 1
                at += 1
            at += 1
            gap = gap << self.s | sum(bit(at + i) << i for i in range(self.s))
            at += self.s
            now += gap
            if now >= target:
                return now == target
        return False


def build():
    from cryptography import x509
    from cryptography.hazmat.primitives.asymmetric import ec, rsa
    from cryptography.hazmat.primitives.serialization import Encoding
    t0 = time.time()
    certificates = {}
    for path in glob.glob(os.path.join(WORK, 'certificates-*.csv')):
        for r in read_csv(path):
            certificates[r['SHA-256 Fingerprint']] = r['X.509 Certificate (PEM)'].strip("' \r\n")
    rows = read_csv(os.path.join(WORK, 'index.csv'))
    urls, left_out = wanted()
    keys = {}  # fingerprint: (public key, its hash)

    def key_of(fingerprint):
        if fingerprint not in keys:
            keys[fingerprint] = None
            if pem := certificates.get(fingerprint):
                try:
                    if hashlib.sha256(x509.load_pem_x509_certificate(pem.encode()).public_bytes(Encoding.DER)).hexdigest().upper() == fingerprint:
                        public = x509.load_pem_x509_certificate(pem.encode()).public_key()
                        keys[fingerprint] = (public, key_hash(public))
                except Exception:
                    pass
        return keys[fingerprint]

    # Keys that sign other companies' certificates: their lists can name a compromised company.
    parents = {k[1] for r in rows if r['Parent SHA-256 Fingerprint'] and (k := key_of(r['Parent SHA-256 Fingerprint']))}
    main, compromised = {}, set()
    refused = collections.Counter()
    refused_lists, reasons, used, old = [], collections.Counter(), 0, 0
    now = datetime.datetime.now(datetime.timezone.utc)
    stolen = (x509.ReasonFlags.key_compromise, x509.ReasonFlags.ca_compromise)
    for url, fingerprints in urls.items():
        path = file_for(url)
        if not os.path.exists(path):
            refused['not fetched'] += 1
            refused_lists.append(('not fetched', url))
            continue
        with open(path, 'rb') as f:
            data = f.read()
        why = None
        try:
            crl = x509.load_pem_x509_crl(data) if data[:11] == b'-----BEGIN ' else x509.load_der_x509_crl(data)
            signer = None
            for fp in fingerprints:
                k = key_of(fp)
                if k and isinstance(k[0], (rsa.RSAPublicKey, ec.EllipticCurvePublicKey)) and crl.is_signature_valid(k[0]):
                    signer = k[1]
                    break
            if not signer:
                why = 'signature not valid for the company that names it'
            else:
                try:
                    if crl.extensions.get_extension_for_class(x509.IssuingDistributionPoint).value.indirect_crl:
                        why = 'lists other companies\' certificates (indirect)'
                except x509.ExtensionNotFound:
                    pass
        except Exception as e:
            why = 'unreadable'
        if why:
            refused[why] += 1
            refused_lists.append((why, url))
            continue
        used += 1
        old += bool(crl.next_update_utc and crl.next_update_utc < now)
        for entry in crl:
            try:
                reason = entry.extensions.get_extension_for_class(x509.CRLReason).value.reason
            except x509.ExtensionNotFound:
                reason = None
            if reason == x509.ReasonFlags.remove_from_crl or entry.serial_number <= 0:
                continue
            h = certificate_hash(signer, entry.serial_number)
            if h not in main:
                main[h] = None
                reasons[reason.name if reason else 'none given'] += 1
            if reason in stolen and signer in parents:
                compromised.add(h)
    with open(os.path.join(WORK, 'fetched.txt')) as f:
        made = int(f.read())
    hashes = list(main)
    out = encode(hashes, list(compromised), made)
    with open(OUT + '.part', 'wb') as f:
        f.write(out)
    os.replace(OUT + '.part', OUT)
    check = Reader(OUT)
    step = max(len(hashes) // 2000, 1)
    missing = sum(not check.has(h) for h in hashes[::step])
    print(f'{used:,} of {len(urls):,} lists used ({left_out:,} Google lists left out), {old} past their own next-update date')
    for why, count in refused.most_common():
        print(f'  left out, {why}: {count}')
    for why, url in refused_lists[:40]:
        print('    ', why[:12], url[:110])
    print('reasons:', ', '.join(f'{k} {v:,}' for k, v in reasons.most_common()))
    print(f'{len(hashes):,} certificates, {len(compromised):,} of them certificate companies\' own with a stolen key')
    print(f'crisp-revoked.bin: {len(out) / 1e6:.1f} MB, SHA-256 {hashlib.sha256(out).hexdigest()}, {time.time() - t0:.0f} s')
    if missing:
        os.remove(OUT)
        raise SystemExit(f'{missing} certificates could not be read back: the file was removed')


def info():
    r = Reader(OUT)
    print(f'{r.count:,} certificates and {r.second:,} certificate companies, lists fetched {datetime.datetime.fromtimestamp(r.made, datetime.timezone.utc):%Y-%m-%d}, '
          f'{len(r.data) / 1e6:.1f} MB; {r.bits} hash bits, so 1 in {(1 << r.bits) // max(r.count, 1):,} good certificates is taken for a revoked one')


def test_list(out, hosts):
    from cryptography import x509
    main, second = [], []
    for spec in hosts:  # HOST, or HOST:ca (its issuer, as a company with a stolen key), or HOST:ca-replaced
        host, _, kind = spec.partition(':')
        text = subprocess.run(['openssl', 's_client', '-connect', host + ':443', '-servername', host, '-showcerts'], input=b'', capture_output=True, timeout=30).stdout.decode('latin1')
        sent = [x509.load_pem_x509_certificate(p.encode()) for p in re.findall(r'-----BEGIN CERTIFICATE-----.+?-----END CERTIFICATE-----', text, re.S)]
        at = 1 if kind else 0
        if len(sent) < at + 2:
            raise SystemExit(f'{host} sent {len(sent)} certificates, {at + 2} are needed')
        h = certificate_hash(key_hash(sent[at + 1].public_key()), sent[at].serial_number)
        main.append(h)
        if kind == 'ca':
            second.append(h)
    with open(out, 'wb') as f:
        f.write(encode(main, second, int(time.time())))
    print(f'{len(main)} certificates, {len(second)} companies: {out}')


if __name__ == '__main__':
    command = sys.argv[1] if len(sys.argv) > 1 else ''
    if command == 'fetch':
        fetch()
    elif command == 'build':
        build()
    elif command == 'info':
        info()
    elif command == 'test-list' and len(sys.argv) > 3:
        test_list(sys.argv[2], sys.argv[3:])
    else:
        sys.exit('usage: revoked-list.py fetch | build | info | test-list OUT HOST...')
