"""Merge the two verified Docker save layouts without rebuilding or contacting a registry."""

import hashlib
import json
from pathlib import Path
import re
import socket
import subprocess
import sys

ARCHES = ("amd64", "arm64")


def require(ok, message):
    if not ok:
        raise SystemExit(message)


def run(*args):
    return subprocess.check_output(args, stdin=subprocess.DEVNULL)


def digest(data):
    return "sha256:" + hashlib.sha256(data).hexdigest()


def read_back(work, source, descriptor, revision):
    arch = descriptor["platform"]["architecture"]
    target = work / f"checked-{arch}"
    local = f"oci:{target}:app"
    run("skopeo", "--override-os", "linux", "--override-arch", arch, "copy", "--preserve-digests",
        "--dest-oci-accept-uncompressed-layers", source, local)
    raw = run("skopeo", "inspect", "--raw", local)
    require(digest(raw) == descriptor["digest"] and len(raw) == descriptor["size"],
            f"{arch} manifest digest or size mismatch")
    manifest = json.loads(raw)
    config = run("skopeo", "inspect", "--raw", "--config", local)
    saved = json.loads((work / arch / "manifest.json").read_bytes())
    tag = f"lumapier-server:{revision[:12]}-{arch}"
    original = [item["Config"] for item in saved if item["RepoTags"] == [tag]]
    require(original == ["blobs/sha256/" + hashlib.sha256(config).hexdigest()]
            and digest(config) == manifest["config"]["digest"] and len(config) == manifest["config"]["size"],
            f"{arch} image configuration changed")
    image = json.loads(config)
    require(image["architecture"] == arch and image["os"] == "linux"
            and image["config"]["Labels"]["org.opencontainers.image.revision"] == revision,
            f"{arch} unexpected platform or source commit")
    require(len(manifest["layers"]) == len(image["rootfs"]["diff_ids"]) > 0, f"{arch} missing layers")
    for layer in manifest["layers"]:
        require(re.fullmatch("sha256:[0-9a-f]{64}", layer["digest"]), "Expected a SHA-256 layer")
        path = target / "blobs" / "sha256" / layer["digest"][7:]
        with path.open("rb") as stream:
            require(path.stat().st_size == layer["size"]
                    and "sha256:" + hashlib.file_digest(stream, "sha256").hexdigest() == layer["digest"],
                    f"{arch} layer digest or size mismatch")
    print(f"PASS  linux/{arch} {tag} at {revision}, config {digest(config)}, manifest {digest(raw)}")


def verify(work, revision):
    require(re.fullmatch("[0-9a-f]{40}", revision), "Expected a full Git commit")
    require([name for _, name in socket.if_nameindex()] == ["lo"], "Expected an isolated network namespace")
    name = f"lumapier-server:{revision[:12]}"
    archive = work / "LumaPier-Server-linux.oci.tar"
    output = f"oci-archive:{archive}:{name}"
    index_digest = work / "index.digest"
    podman = ("podman", "--storage-driver=vfs", "--root", work / "store", "--runroot", work / "run",
              "--tmpdir", work / "tmp", "manifest")
    local = "localhost/" + name
    run(*podman, "create", local)
    for arch in ARCHES:
        # Docker 28 exports an OCI layout alongside manifest.json. Reading it directly keeps the original config.
        require((work / arch / "oci-layout").is_file() and (work / arch / "index.json").is_file(),
                f"{arch} offline Docker archive does not contain an OCI layout")
        run(*podman, "add", local, f"oci:{work / arch}:{revision[:12]}-{arch}")
    run(*podman, "push", "--all", "--format", "oci", "--digestfile", index_digest, local, output)
    raw = run("skopeo", "inspect", "--raw", output)
    require(digest(raw) == index_digest.read_text(encoding="ascii").strip(), "OCI index digest mismatch")
    index = json.loads(raw)
    descriptors = index["manifests"]
    require(index["schemaVersion"] == 2 and index["mediaType"] == "application/vnd.oci.image.index.v1+json"
            and sorted((d["platform"]["os"], d["platform"]["architecture"]) for d in descriptors)
            == [("linux", arch) for arch in ARCHES], "Expected only linux/amd64 and linux/arm64")
    for descriptor in descriptors:
        read_back(work, output, descriptor, revision)
    archive.chmod(0o644)
    print(f"PASS  {name} OCI index {digest(raw)}")


if __name__ == "__main__":
    verify(Path(sys.argv[1]).resolve(strict=True), sys.argv[2])
