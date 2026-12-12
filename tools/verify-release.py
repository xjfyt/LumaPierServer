"""Validate both deploy/offline.sh archives and stage only their four release attachments."""
import argparse
from contextlib import ExitStack
import hashlib
import json
from pathlib import Path, PurePosixPath
import re
import shutil
import tarfile
import tempfile
import zlib


FILES = set("""
LICENSE README.md REVISION images.tar.gz images.tar.gz.sha256
deploy/.gitattributes deploy/.gitignore deploy/prepare.sh deploy/compose.yaml deploy/init-db.sql
deploy/backup.sh deploy/restore.py deploy/install-client.sh deploy/nginx.conf.example deploy/image.txt
docs/README.md docs/02-getting-started/02-offline.md docs/03-config/01-network.md
docs/03-config/02-proxy.md docs/05-maintenance/01-recovery.md docs/05-maintenance/02-operations.md
docs/assets/backup.png docs/assets/backup-failure.png
""".split())
POSTGRES = "postgres:17.10-alpine"
HASH = r"[0-9a-f]{64}"


def require(condition, message):
    if not condition:
        raise SystemExit(f"Release verification failed: {message}")


def checksum(stream, filename):
    return f"{hashlib.file_digest(stream, 'sha256').hexdigest()}  {filename}\n".encode("ascii")


def members(archive):
    seen = set()
    for entry in archive:
        require(entry.name not in seen and len(seen) < 512, "duplicate or excessive archive entries")
        seen.add(entry.name)
        require((entry.isdir() and entry.size == 0) or
                (entry.type in (tarfile.REGTYPE, tarfile.AREGTYPE) and entry.size > 0 and not entry.sparse),
                "unexpected archive entry type or size")
        yield entry
    # Consume the gzip trailer and permit only zero padding after the tar terminator.
    require(not archive.fileobj.read(65536).strip(b"\0") and not archive.fileobj.read(1), "unexpected tar tail")


def verify_images(stream, app, arch, revision):
    metadata, layers = {}, set()
    with tarfile.open(fileobj=stream, mode="r:gz") as archive:
        for entry in members(archive):
            name = entry.name
            if entry.isdir():
                require(name in ("blobs", "blobs/sha256") or re.fullmatch(HASH, name), "invalid Docker directory")
                continue
            if name in ("repositories", "index.json", "oci-layout") or re.fullmatch(HASH + r"/(VERSION|json)", name):
                continue
            blob = re.fullmatch("blobs/sha256/" + HASH, name)
            if blob or re.fullmatch(HASH + "/layer.tar", name):
                layers.add(name)
            else:
                require(name == "manifest.json" or re.fullmatch(HASH + r"\.json", name), "invalid Docker member")
            if entry.size <= 256 * 1024:
                metadata[name] = archive.extractfile(entry).read()

    manifest = json.loads(metadata["manifest.json"])
    require(isinstance(manifest, list) and len(manifest) == 2, "expected two Docker images")
    expected = {app, POSTGRES}
    for image in manifest:
        tags = image["RepoTags"]
        require(isinstance(tags, list) and len(tags) == 1 and tags[0] in expected, "unexpected Docker tag")
        expected.remove(tags[0])
        require(isinstance(image["Layers"], list) and image["Layers"] and
                all(layer in layers for layer in image["Layers"]), "missing Docker layer")
        path = image["Config"]
        raw = metadata[path]
        digest = hashlib.sha256(raw).hexdigest()
        require(path in (f"blobs/sha256/{digest}", f"{digest}.json"), "Docker config digest mismatch")
        config = json.loads(raw)
        require(config["os"] == "linux" and config["architecture"] == arch, "Docker platform mismatch")
        if tags[0] == app:
            require(config["config"]["Labels"]["org.opencontainers.image.revision"] == revision,
                    "Docker revision mismatch")


def verify_bundle(path, arch, revision):
    root = path.name.removesuffix(".tar.gz")
    app = f"lumapier-server:{revision[:12]}-{arch}"
    with path.open("rb") as source:
        require(path.with_suffix(".gz.sha256").read_bytes() == checksum(source, path.name), "archive SHA-256 mismatch")
    files = {f"{root}/{name}" for name in FILES}
    dirs = {str(parent) for name in files for parent in PurePosixPath(name).parents if parent.name}
    expected = {f"{root}/REVISION": f"{revision}\n".encode(), f"{root}/deploy/image.txt": f"{app}\n".encode()}
    with tarfile.open(path, "r:gz") as archive:
        for entry in members(archive):
            allowed = dirs if entry.isdir() else files
            require(entry.name in allowed, "unexpected offline package member")
            allowed.remove(entry.name)
            if entry.name in expected or entry.name == f"{root}/images.tar.gz.sha256":
                require(entry.size <= 256, "invalid metadata size")
                data = archive.extractfile(entry).read()
                if entry.name in expected:
                    require(data == expected[entry.name], "incorrect REVISION or image.txt")
                else:
                    declared = data
            elif entry.name == f"{root}/images.tar.gz":
                with archive.extractfile(entry) as images:
                    computed = checksum(images, "images.tar.gz")
                    images.seek(0)
                    verify_images(images, app, arch, revision)
    require(not files and not dirs, "incomplete offline package")
    require(declared == computed, "images.tar.gz SHA-256 mismatch")


def verify(source, output, revision):
    require(re.fullmatch("[0-9a-f]{40}", revision), "expected a lowercase 40-character Git revision")
    require(all(p.is_dir() and not p.is_symlink() for p in (source, output)), "expected two real directories")
    source, output = source.resolve(), output.resolve()
    require(not output.is_relative_to(source) and not any(output.iterdir()), "use a separate empty output directory")
    require(not output.is_relative_to(Path(__file__).resolve().parents[1] / "deploy") and
            not any((p / "compose.yaml").is_file() and (p / ".env").is_file() for p in output.parents),
            "output must be outside the deployment tree")
    folders = {source / f"LumaPier-Server-linux-{arch}": arch for arch in ("amd64", "arm64")}
    require(set(source.iterdir()) == folders.keys(), "expected exactly the amd64 and arm64 artifacts")
    with tempfile.TemporaryDirectory(dir=output) as stage:
        for folder, arch in folders.items():
            require(folder.is_dir() and not folder.is_symlink(), "invalid artifact directory")
            pair = {folder / (folder.name + suffix) for suffix in (".tar.gz", ".tar.gz.sha256")}
            require(set(folder.iterdir()) == pair, "unexpected artifact contents")
            for path in pair:
                require(path.is_file() and not path.is_symlink(), "expected regular artifact files")
                if path.suffix == ".sha256":
                    require(path.stat().st_size <= 256, "invalid checksum size")
                shutil.copyfile(path, Path(stage) / path.name)
            verify_bundle(Path(stage) / f"{folder.name}.tar.gz", arch, revision)
            print(f"PASS  {arch} archive, checksums, image tags, platform and revision")
        with ExitStack() as rollback:
            for path in Path(stage).iterdir():
                target = output / path.name
                target.hardlink_to(path)
                rollback.callback(target.unlink)
            rollback.pop_all()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("revision")
    args = parser.parse_args()
    try:
        verify(args.source, args.output, args.revision)
    except (OSError, tarfile.TarError, zlib.error, EOFError, KeyError, TypeError, ValueError, RecursionError):
        raise SystemExit("Release verification failed: unreadable or malformed archive, Docker metadata or directory")
