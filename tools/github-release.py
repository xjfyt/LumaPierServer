"""Verify pinned GitHub builds. Only a matching tag can publish a stable or beta release."""
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import time
from zipfile import ZipFile

REPO = "xjfyt/LumaPierServer"
BRANCH = "main"
WORKFLOWS = {"images": "lumapier-images.yml", "checks": "lumapier.yml"}
MANIFEST = Path(".github/lumapier-release.json")
BETA = re.compile(r"v[0-9]+\.[0-9]+\.[0-9]+-beta\.([0-9]+)")
STABLE = re.compile(r"v(?:0|[1-9][0-9]*)(?:\.(?:0|[1-9][0-9]*)){2}")
NOTES = Path("docs/08-progress/04-beta9.md")
TITLE = "LumaPierServer"


def require(ok, message):
    if not ok:
        raise SystemExit(message)


def is_beta(version):
    if BETA.fullmatch(version):
        return True
    require(STABLE.fullmatch(version), "Expected a stable or beta version")
    return False


def release_notes(version):
    beta = is_beta(version)
    suffix = "beta" + version.rsplit(".", 1)[1] if beta else "release-" + version[1:].replace(".", "")
    paths = [NOTES] if version == "v0.1.0-beta.9" else list(
        NOTES.parent.glob(f"[0-9][0-9]-{suffix}.md"))
    require(len(paths) == 1 and paths[0].is_file() and not paths[0].is_symlink(),
            "Expected exactly one release note for this version")
    notes = paths[0].read_text(encoding="utf8")
    if not beta:
        # The compact filename alone cannot distinguish e.g. 1.23.4 from 12.3.4.
        heading = notes.partition("\n")[0]
        require(heading.startswith("# ") and version in heading.split(), "Check the stable release heading")
    require(version in notes and "## 一、" in notes and "## 二、" in notes, "Check release notes")
    return notes


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def api(path):
    return json.loads(subprocess.check_output(["gh", "api", "repos/" + REPO + path]))


def run_info(key, definition):
    number = definition["id"]
    sha = definition["commit"]
    require(type(number) is int and number > 0 and re.fullmatch("[0-9a-f]{40}", sha), "Invalid build selector")
    run = api(f"/actions/runs/{number}")
    require(run["id"] == number and run["status"] == "completed"
            and run["repository"]["full_name"] == run["head_repository"]["full_name"] == REPO
            and run["head_branch"] == BRANCH and run["head_sha"] == sha
            and run["event"] in ("push", "workflow_dispatch") and run["conclusion"] == "success"
            and run["path"] == ".github/workflows/" + WORKFLOWS[key], f"Check failed for {key} run {number}")
    subprocess.run(["git", "merge-base", "--is-ancestor", sha, "HEAD"], check=True)
    print(f"PASS  {key} run {number} at {sha}")
    return run


def fetch(folder, definition):
    number = definition["id"]
    artifacts = api(f"/actions/runs/{number}/artifacts?per_page=100")["artifacts"]
    for name, pinned in definition["artifacts"].items():
        require(re.fullmatch(r"LumaPier-[a-zA-Z0-9-]+", name) and re.fullmatch("sha256:[a-f0-9]{64}", pinned),
                "Invalid artifact selector")
        found = [a for a in artifacts if a["name"] == name and not a["expired"]]
        require(len(found) == 1 and found[0]["digest"] == pinned, f"Missing or changed artifact {name}")
        item = found[0]
        require(item["workflow_run"]["id"] == number and item["workflow_run"]["head_sha"] == definition["commit"],
                "Unexpected artifact source")
        archive = folder.parent / (name + ".zip")
        with archive.open("xb") as output:
            subprocess.run(["gh", "api", f"/repos/{REPO}/actions/artifacts/{item['id']}/zip"],
                           stdout=output, check=True)
        require(archive.stat().st_size == item["size_in_bytes"] and "sha256:" + digest(archive) == pinned,
                f"GitHub ZIP verification failed for {name}")
        destination = folder / name
        destination.mkdir()
        with ZipFile(archive) as z:
            for member in z.infolist():
                require(re.fullmatch(r"[a-zA-Z0-9][a-zA-Z0-9_.-]*", member.filename)
                        and 0 < member.file_size < 1024 ** 3, "Unexpected artifact path or size")
                with z.open(member) as src, (destination / member.filename).open("xb") as out:
                    shutil.copyfileobj(src, out)
        print(f"PASS  {name} outer digest and size")


def validate_sources(runs):
    rev = runs["images"]["commit"]
    require(runs["checks"]["commit"] == rev, "The workspace and images must use one commit")
    subprocess.run(["git", "diff", "--quiet", rev, "HEAD", "--", "Cargo.toml", "Cargo.lock", "Dockerfile",
                    ".dockerignore", "conf", "crates", "deploy", "resources", "vendor", "web", "LICENSE",
                    ".github/workflows/lumapier.yml", ".github/workflows/lumapier-images.yml",
                    "tools/verify-image.sh", "tools/verify-index.py", "tools/verify-proxy.py", "tools/console-smoke",
                    "tools/smoke_*.py", "docs/02-getting-started/02-offline.md", "docs/03-config",
                    "docs/05-maintenance", "docs/assets/backup*.png", "docs/self-signed-client.*.md"], check=True)


def package(source, output, runs):
    subprocess.run([sys.executable, "-B", "tools/verify-release.py", source, output,
                    runs["images"]["commit"]], check=True)


def release_inputs(plan):
    notes = release_notes(plan["version"])
    runs = plan["runs"]
    require(set(runs) == WORKFLOWS.keys(), "Unexpected or missing workflow")
    for key, definition in runs.items():
        fields = {"id", "commit", "artifacts"} if key == "images" else {"id", "commit"}
        require(set(definition) == fields, f"Unexpected or missing fields for {key}")
    require(set(runs["images"]["artifacts"]) == {"LumaPier-Server-linux-amd64", "LumaPier-Server-linux-arm64"},
            "Expected precisely the two native deployment archives")
    return runs, notes


def stage(work, plan):
    runs, notes = release_inputs(plan)
    source, output = work / "artifacts", work / "release"
    source.mkdir()
    output.mkdir()
    for key, definition in runs.items():
        run_info(key, definition)
    validate_sources(runs)
    for definition in runs.values():
        if "artifacts" in definition:
            fetch(source, definition)
    package(source, output, runs)
    files = sorted(p.name for p in output.iterdir())
    require(len(files) == 4, "Incorrect release asset count")
    build = {"repository": REPO, "version": plan["version"], "revision": os.environ["GITHUB_SHA"],
             "distribution": "prerelease" if is_beta(plan["version"]) else "release",
             "runs": runs, "assets": files}
    (output / "BUILDINFO.json").write_text(json.dumps(build, indent=2, sort_keys=True) + "\n", encoding="utf8")
    prefix = f"https://github.com/{REPO}/releases/download/{plan['version']}/"
    links = set(re.findall(r"\]\(" + re.escape(prefix) + r"([^\s)]+)\)", notes))
    require(links == {*files, "BUILDINFO.json", "SHA256SUMS"}, "Check the download links in the release notes")
    (output / "RELEASE.zh-CN.md").write_text(notes, encoding="utf8")
    lines = [f"{digest(p)}  {p.name}\n" for p in sorted(output.iterdir())]
    (output / "SHA256SUMS").write_text("".join(lines), encoding="ascii")
    print(f"PASS  {len(lines) + 1} release attachments, including provenance and checksums")


def publish(output, tag):
    beta = is_beta(tag)
    require(os.environ["GITHUB_REF"] == "refs/tags/" + tag, "Only publish the reviewed tag")
    subprocess.run(["git", "merge-base", "--is-ancestor", "HEAD", "origin/" + BRANCH], check=True)
    subprocess.run(["sha256sum", "--strict", "--check", "SHA256SUMS"], cwd=output, check=True)
    files = {p.name: p for p in output.iterdir()}
    expected = {name: ("sha256:" + digest(p), p.stat().st_size) for name, p in files.items()}
    title = f"{TITLE} {tag} · " + ("预发行版" if beta else "正式版")
    notes = files["RELEASE.zh-CN.md"]
    gh = ["gh", "release"]

    def matches():
        return [r for r in api("/releases?per_page=100") if r["tag_name"] == tag]

    existing = matches()
    if not existing:
        require(subprocess.check_output(["git", "rev-parse", f"refs/tags/{tag}^{{commit}}"],
                                        text=True).strip() == os.environ["GITHUB_SHA"], "Tag changed")
        request = {"tag_name": tag, "target_commitish": os.environ["GITHUB_SHA"], "name": title,
                   "body": notes.read_text(encoding="utf8"), "draft": True, "prerelease": beta,
                   "make_latest": "false"}
        draft = json.loads(subprocess.check_output(
            ["gh", "api", "--method", "POST", f"repos/{REPO}/releases", "--input", "-"],
            input=json.dumps(request).encode()))
        require(draft["tag_name"] == tag and draft["draft"] and draft["prerelease"] is beta, "Unexpected draft")
        # GitHub may return the new draft before the list used by gh release upload can see it.
        for delay in (1, 2, 4, 8, 15):
            time.sleep(delay)
            existing = matches()
            if existing:
                break
        require(len(existing) == 1 and existing[0]["id"] == draft["id"],
                "New draft not visible yet or ID changed. Verify the existing draft before retrying.")
    require(len(existing) == 1, "Cannot identify the release")
    release = existing[0]
    require(release["prerelease"] is beta and release["name"] == title
            and release["body"].replace("\r\n", "\n").strip() == notes.read_text(encoding="utf8").strip(),
            "Release notes or type differ. Do not overwrite an existing release.")

    def uploaded():
        rows = api(f"/releases/{release['id']}/assets?per_page=100")
        require(all(a["state"] == "uploaded" for a in rows),
                "Incomplete upload. Review the failed draft attachment before retrying.")
        result = {a["name"]: (a.get("digest"), a["size"]) for a in rows}
        require(len(result) == len(rows) and result.items() <= expected.items(),
                "Unexpected release asset, size or digest")
        return result

    present = uploaded()
    if release["draft"]:
        missing = [path for name, path in sorted(files.items()) if name not in present]
        if missing:
            subprocess.run([*gh, "upload", tag, *missing], check=True)
        require(uploaded() == expected, "Incomplete draft")
        flags = ["--prerelease", "--latest=false"] if beta else ["--prerelease=false", "--latest"]
        subprocess.run([*gh, "edit", tag, "--draft=false", *flags], check=True)
    final = api("/releases/tags/" + tag)
    require(final["id"] == release["id"] and final["prerelease"] is beta and not final["draft"]
            and uploaded() == expected, "Published version does not match draft")
    print(f"PASS  {final['html_url']} with all {len(expected)} verified attachments")


def main():
    plan = json.loads(MANIFEST.read_text(encoding="utf8"))
    tag = plan["version"]
    is_beta(tag)
    require(os.environ.get("RUNNER_ENVIRONMENT") == "github-hosted" and os.environ["GITHUB_REPOSITORY"] == REPO
            and os.environ["GITHUB_REF"] in ("refs/heads/" + BRANCH, "refs/tags/" + tag)
            and subprocess.check_output(["git", "rev-parse", "HEAD"], text=True).strip() == os.environ["GITHUB_SHA"],
            "Expected a GitHub-hosted build from this repository")
    work = Path(os.environ["RUNNER_TEMP"]) / "lumapier-release"
    if sys.argv[1:] == ["stage"]:
        work.mkdir()
        stage(work, plan)
    elif sys.argv[1:] == ["publish"]:
        publish(work / "release", tag)
    else:
        raise SystemExit("Expected stage or publish")


if __name__ == "__main__":
    main()
