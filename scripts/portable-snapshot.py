"""Portable snapshots: create a ZIP or verify/unpack into a new folder."""
import hashlib
import errno
import json
import os
import shutil
from pathlib import Path
import stat
import sys
import tempfile
import time
import zipfile

LIMIT = 20 * 1024**3
COUNT = 200_000
# Keep embedded for standalone restores; snapshot_smoke.py checks the shared policy.
EXCLUDED = [Path(p) for p in json.loads('''[".ssh", ".gnupg", ".mozilla", ".zen", ".netrc", ".aws", ".kube", ".config/google-chrome", ".config/chromium", ".config/BraveSoftware", ".config/microsoft-edge", ".config/zen", ".config/rclone", ".local/share/keyrings", ".local/share/kwalletd", ".var/app/org.mozilla.firefox", ".var/app/org.chromium.Chromium", ".var/app/com.google.Chrome", ".var/app/com.brave.Browser", ".var/app/app.zen_browser.zen", ".config/archeasy/ask-ai", ".config/mozilla", ".thunderbird", ".config/thunderbird", ".config/vivaldi", ".config/opera", ".config/gh/hosts.yml", ".docker/config.json", ".password-store", ".local/share/password-store", ".config/Bitwarden", ".var/app/org.mozilla.Thunderbird"]''')]

# Regenerable caches, Chromium/Electron session stores (cookies, tokens),
# dependency folders and VM images, skipped anywhere below a selection.
SKIP_NAMES = {
    'Cache', 'cache', '.cache', 'Code Cache', 'GPUCache', 'DawnCache', 'DawnGraphiteCache',
    'DawnWebGPUCache', 'GrShaderCache', 'GraphiteDawnCache', 'ShaderCache', 'CachedData',
    'CachedExtensions', 'CachedExtensionVSIXs', 'CachedProfilesData', 'Crashpad',
    'Service Worker', 'blob_storage', 'Shared Dictionary', 'CacheStorage', 'WebStorage',
    'Cookies', 'Cookies-journal', 'Local Storage', 'Session Storage', 'IndexedDB',
    'Login Data', 'Login Data-journal', 'Web Data', 'Web Data-journal', 'Trust Tokens',
    'Trust Tokens-journal', 'Network Persistent State', 'SingletonLock', 'SingletonSocket',
    'SingletonCookie', 'node_modules', 'component_crx_cache', 'vm_bundles', '__pycache__',
}


class Progress:
    """Writes {phase, done, total, files, files_total} for the GUI to poll."""
    def __init__(self, path):
        self.path = Path(path) if path else None
        self.phase, self.done, self.total, self.files, self.files_total = 'scan', 0, 0, 0, 0
        self.last = 0.0

    def report(self, phase=None, force=False):
        if phase:
            self.phase, force = phase, True
        now = time.monotonic()
        if not self.path or (not force and now - self.last < 0.2):
            return
        self.last = now
        part = self.path.with_name(self.path.name + '.part')
        try:
            part.write_text(json.dumps({'phase': self.phase, 'done': self.done, 'total': self.total,
                                        'files': self.files, 'files_total': self.files_total}))
            os.replace(part, self.path)
        except OSError:
            pass


def excluded(home, path):
    relative = path.relative_to(home)
    return any(relative == e or e in relative.parents for e in EXCLUDED)


def measure(home, paths, progress):
    """Estimate bytes/files with the same skip rules, so the bar has a total."""
    def walk(path, selected):
        if excluded(home, path) or (not selected and path.name in SKIP_NAMES):
            return
        try:
            meta = path.lstat()
        except OSError:
            return
        if stat.S_ISDIR(meta.st_mode):
            try:
                children = list(path.iterdir())
            except OSError:
                return
            for child in children:
                walk(child, False)
        elif stat.S_ISREG(meta.st_mode):
            progress.total += meta.st_size
            progress.files_total += 1
            progress.report()
    for path in paths:
        walk(path, True)


def safe(name):
    if not isinstance(name, str) or '\\' in name or any(p in ('', '.', '..') for p in name.split('/')):
        raise ValueError('Unsafe archive path: ' + str(name))
    return name


def create(req):
    home = Path(req['home']).resolve(strict=True)
    target = Path(req['destination'])
    target = target.parent.resolve(strict=True) / target.name
    paths = [Path(p) for p in req['paths']]
    for path in paths:
        relative = path.relative_to(home)
        if not relative.parts or '..' in relative.parts:
            raise ValueError('Select paths inside home, not the whole home directory.')
        for parent in [path, *path.parents]:
            if parent == home:
                break
            if parent.is_symlink():
                raise ValueError('Linked selection: ' + str(path))
        if not path.exists():
            raise ValueError('Missing selection: ' + str(path))
        if path == target or path in target.parents:
            raise ValueError('Save the ZIP outside selected folders.')
    entries, seen = [], set()
    total = skipped = 0
    progress = Progress(req.get('progress'))
    progress.report('scan')
    measure(home, paths, progress)
    progress.report('copy')
    with tempfile.TemporaryDirectory(prefix='.archeasy-snapshot-', dir=target.parent) as temporary:
        stage = Path(temporary)/'snapshot.zip'
        with zipfile.ZipFile(stage, 'w', zipfile.ZIP_DEFLATED) as archive:
            spool_dir = Path(temporary)

            def copy(path, before):
                """Copy to a private spool and verify; None if it changed or is unreadable."""
                digest, size = hashlib.sha256(), 0
                spool = spool_dir/'file.part'
                try:
                    fd = os.open(path, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK)
                except OSError:
                    return None
                with os.fdopen(fd, 'rb') as source, open(spool, 'wb') as output:
                    opened = os.fstat(source.fileno())
                    if not stat.S_ISREG(opened.st_mode) or (opened.st_dev, opened.st_ino) != (before.st_dev, before.st_ino):
                        return None
                    try:
                        while block := source.read(1024*1024):
                            size += len(block)
                            if size > before.st_size:
                                return None
                            digest.update(block)
                            output.write(block)
                    except OSError:
                        return None
                    after = os.fstat(source.fileno())
                if size != before.st_size or (before.st_mtime_ns, before.st_ctime_ns) != (after.st_mtime_ns, after.st_ctime_ns):
                    return None
                return spool, size, digest.hexdigest()

            def add(path, selected=False):
                nonlocal total, skipped
                relative = path.relative_to(home)
                if any(relative == excluded or excluded in relative.parents for excluded in EXCLUDED):
                    skipped += 1
                    return
                if not selected and path.name in SKIP_NAMES:
                    skipped += 1
                    return
                name = safe('home/' + path.relative_to(home).as_posix())
                if name in seen:
                    return
                seen.add(name)
                if len(seen) > COUNT:
                    raise ValueError('Snapshot exceeds 200,000 entries')
                try:
                    before = path.lstat()
                except OSError:
                    skipped += 1
                    return
                mode = stat.S_IMODE(before.st_mode) & 0o777
                if stat.S_ISLNK(before.st_mode) or not (stat.S_ISDIR(before.st_mode) or stat.S_ISREG(before.st_mode)):
                    skipped += 1
                elif stat.S_ISDIR(before.st_mode):
                    try:
                        children = sorted(path.iterdir())
                    except OSError:
                        if selected:
                            raise
                        skipped += 1
                        return
                    entries.append({'path': name, 'directory': True, 'mode': mode})
                    for child in children:
                        add(child)
                else:
                    if total + before.st_size > LIMIT:
                        raise ValueError('Snapshot exceeds 20 GiB. Untick large folders or add smaller ones.')
                    copied = copy(path, before)
                    if copied is None:
                        # Live app state (a database being written, a lock) is
                        # skipped inside folders; a file picked directly must save.
                        if selected:
                            raise ValueError('File changed or unreadable during backup: ' + str(path) + '. Close the app using it and try again.')
                        skipped += 1
                        return
                    spool, size, digest = copied
                    with open(spool, 'rb') as source, archive.open(name, 'w', force_zip64=True) as output:
                        while block := source.read(1024*1024):
                            output.write(block)
                            # Compression is the slow step, so count bytes here.
                            progress.done += len(block)
                            progress.report()
                    spool.unlink()
                    total += size
                    progress.files += 1
                    progress.report()
                    entries.append({'path': name, 'size': size, 'mode': mode, 'sha256': digest})
            for path in paths:
                add(path, selected=True)
            if req.get('script'):
                archive.writestr('my-system.sh', req['script'])
            archive.writestr('restore-snapshot.py', req['helper'])
            archive.writestr('README.txt', 'ArchEasy snapshot\n\nExtract restore-snapshot.py and run:\npython3 restore-snapshot.py restore snapshot.zip NEW_FOLDER\n\nFiles are verified and unpacked into NEW_FOLDER. Review home/ then copy desired files into your home. Existing live files are never changed by unpacking.\nOn Arch Linux, review and run: bash NEW_FOLDER/my-system.sh (if included).\nThis reinstalls current repository packages and restores bundled managed configs with rollback backups. Vendor/unavailable packages need their original sources.\nCustom apps need their source/binaries: include Projects, .local/bin, .local/share/applications and relevant app data when taking snapshots.\nLinks/special files are skipped. This ZIP may contain passwords/tokens; keep it private.\n')
            archive.writestr('manifest.json', json.dumps({'format': 'archeasy-snapshot-v1', 'created': time.strftime('%Y-%m-%dT%H:%M:%S%z'), 'selections': [str(p.relative_to(home)) for p in paths], 'entries': entries, 'bytes': total, 'skipped': skipped, 'excluded_sensitive_paths': [str(p) for p in EXCLUDED], 'apps': bool(req.get('script'))}, indent=2))
        progress.report('finish')
        stage.chmod(0o600)
        try:
            os.link(stage, target)
        except OSError as error:
            if error.errno not in (errno.EPERM, errno.EOPNOTSUPP, errno.ENOSYS, errno.EXDEV):
                raise
            # Some destination filesystems cannot hard-link. O_EXCL keeps the
            # same no-overwrite guarantee, including existing symbolic links.
            fd = os.open(target, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
            try:
                with os.fdopen(fd, 'wb') as output, stage.open('rb') as source:
                    shutil.copyfileobj(source, output)
                    output.flush()
                    os.fsync(output.fileno())
            except BaseException:
                target.unlink()
                raise
    return f'Saved {target}: {len(entries)} entries, {total:,} bytes; skipped {skipped} caches, sensitive paths, busy files and links/special files.'


def restore_config_zip(archive, infos, target):
    """Unpack a Cloud Backup "Save to local file" ZIP (files/ + manifest.json)."""
    for info in infos:
        if info.filename != 'manifest.json' and not info.filename.startswith('files/'):
            raise ValueError('Unexpected entry in config backup: ' + info.filename)
        if stat.S_ISLNK(info.external_attr >> 16):
            raise ValueError('Unsupported archive entry')
    target.mkdir(mode=0o700)
    try:
        for info in infos:
            path = target/info.filename
            if info.is_dir():
                path.mkdir(parents=True, exist_ok=True, mode=0o700)
                continue
            path.parent.mkdir(parents=True, exist_ok=True, mode=0o700)
            with archive.open(info) as stream, path.open('xb') as output:
                shutil.copyfileobj(stream, output, 1024*1024)
            path.chmod(0o600)
    except BaseException as error:
        raise ValueError(f'{error}; incomplete output retained at {target}') from error
    return f'Unpacked config backup to {target}. Review files/ and copy what you want back into your home folder.'


def restore(source, destination):
    target = Path(destination)
    if target.exists() or target.is_symlink():
        raise ValueError('Destination must be a new folder; existing folders are never overwritten.')
    with zipfile.ZipFile(source) as archive:
        infos = archive.infolist()
        if len(infos) > COUNT+4 or sum(i.file_size for i in infos) > LIMIT + 64*1024**2:
            raise ValueError('Archive exceeds snapshot limits')
        names = [safe(i.filename.rstrip('/') if i.is_dir() else i.filename) for i in infos]
        if len(names) != len(set(names)):
            raise ValueError('Duplicate archive paths')
        if archive.getinfo('manifest.json').file_size > 64*1024**2:
            raise ValueError('Manifest exceeds limits')
        manifest = json.loads(archive.read('manifest.json'))
        if manifest.get('format_version') == 1 and 'sources_relative_to_home' in manifest:
            return restore_config_zip(archive, infos, target)
        if manifest.get('format') != 'archeasy-snapshot-v1':
            raise ValueError('Unsupported snapshot format')
        records = manifest['entries']
        if len(records) > COUNT:
            raise ValueError('Too many entries')
        expected, directories, seen = {}, {}, set()
        for entry in records:
            name = safe(entry['path'])
            if not name.startswith('home/') or name in seen:
                raise ValueError('Invalid manifest entry')
            seen.add(name)
            if entry.get('directory'):
                directories[name] = entry
            else:
                expected[name] = entry
        extras = {'manifest.json', 'README.txt', 'restore-snapshot.py', 'my-system.sh'}
        if set(names) - set(expected) - extras or set(expected) - set(names):
            raise ValueError('Archive and manifest disagree')
        target.mkdir(mode=0o700)
        try:
            for name in directories:
                (target/name).mkdir(parents=True, exist_ok=True, mode=0o700)
            for info in infos:
                if stat.S_ISLNK(info.external_attr >> 16) or info.is_dir():
                    raise ValueError('Unsupported archive entry')
                path = target/info.filename
                path.parent.mkdir(parents=True, exist_ok=True, mode=0o700)
                digest = hashlib.sha256()
                with archive.open(info) as stream, path.open('xb') as output:
                    while block := stream.read(1024*1024):
                        output.write(block)
                        digest.update(block)
                path.chmod(0o600)
                if info.filename in expected:
                    entry = expected[info.filename]
                    if path.stat().st_size != entry['size'] or digest.hexdigest() != entry['sha256']:
                        raise ValueError('Checksum mismatch: ' + info.filename)
                    path.chmod(int(entry['mode']) & 0o777)
            for name, entry in sorted(directories.items(), key=lambda pair: len(pair[0]), reverse=True):
                (target/name).chmod(int(entry['mode']) & 0o777)
        except BaseException as error:
            raise ValueError(f'{error}; incomplete output retained at {target}') from error
    return f'Verified and unpacked to {target}. Review home/ and README.txt. Run my-system.sh on Arch to reinstall apps, if included.'


if __name__ == '__main__':
    os.umask(0o077)
    try:
        if len(sys.argv) == 4 and sys.argv[1] == 'restore':
            print(restore(sys.argv[2], sys.argv[3]))
        else:
            req = json.load(sys.stdin)
            print(restore(req['source'], req['destination']) if req.get('action') == 'restore' else create(req))
    except Exception as error:
        print(str(error), file=sys.stderr)
        sys.exit(1)
