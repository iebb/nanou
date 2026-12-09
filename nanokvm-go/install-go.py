#!/usr/bin/env python3
"""Stream a fresh NanoU installation over SSH without staging a ZIP on the device."""

import argparse
import getpass
import io
import json
import re
import shlex
import stat
import subprocess
import tarfile
import zipfile
from pathlib import Path, PurePosixPath

APP_ID = "com.nanou.remote"
MANIFEST = "remote/app.json"
DESTINATION = "/kvmcomm/apps/remote"
INSTALL = f"""
set -eu
umask 077
destination={shlex.quote(DESTINATION)}
if [ -e "$destination" ] || [ -L "$destination" ]; then
    echo "NanoU destination already exists. Keep the existing app and its pairing." >&2
    exit 1
fi
stage=$(mktemp -d /kvmcomm/apps/_nanou-install.XXXXXX)
trap 'rm -rf -- "$stage"' EXIT
umask 022
tar -xpf - -C "$stage"
test -f "$stage/app.json"
test -f "$stage/main.py"
test -x "$stage/bin/uuremote-server"
chmod 0755 "$stage"
mv -T -n -- "$stage" "$destination"
if [ -d "$stage" ]; then
    echo "The NanoU destination was created during installation." >&2
    exit 1
fi
"""


def package_entries(archive):
    names = set()
    for member in archive.infolist():
        name = PurePosixPath(member.filename)
        mode = member.external_attr >> 16
        if (name.is_absolute() or ".." in name.parts or name.parts[:1] != ("remote",)
                or stat.S_IFMT(mode) not in (0, stat.S_IFREG, stat.S_IFDIR)):
            raise ValueError("Unexpected ZIP entry. Use the NanoU ARMv7 build.")
        if not member.is_dir():
            if name in names:
                raise ValueError("Duplicate entry in the NanoU ZIP.")
            names.add(name)
            if len(name.parts) == 1:
                raise ValueError("Expected the NanoU files under the remote directory.")
            yield member, name.relative_to("remote").as_posix()


def write_package(archive, entries, manifest, output):
    with tarfile.open(fileobj=output, mode="w|") as stream:
        for entry, relative in entries:
            if relative == "app.json":
                continue
            member = tarfile.TarInfo(relative)
            member.mode = 0o755 if entry.external_attr >> 16 & 0o111 else 0o644
            member.size = entry.file_size
            with archive.open(entry) as data:
                stream.addfile(member, data)
        member = tarfile.TarInfo("app.json")
        member.mode = 0o600
        data = json.dumps(manifest, ensure_ascii=False, indent=2).encode() + b"\n"
        member.size = len(data)
        stream.addfile(member, io.BytesIO(data))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("target", help="SSH destination with root access, such as root@192.168.1.42")
    parser.add_argument("archive", type=Path, help="Path to the built NanoU-armv7.zip")
    parser.add_argument("--kvm-user", default="admin", help="Local NanoKVM web username")
    parser.add_argument("--tls-pin", required=True, help="Verified SHA-256 fingerprint of the NanoKVM HTTPS certificate")
    args = parser.parse_args()
    pin = args.tls_pin.replace(":", "").lower()
    if not re.fullmatch("[0-9a-f]{64}", pin) or not args.kvm_user.strip():
        parser.error("Supply a verified SHA-256 fingerprint and a nonempty KVM username.")
    try:
        with zipfile.ZipFile(args.archive) as archive:
            entries = list(package_entries(archive))
            manifest = json.loads(archive.read(MANIFEST))
            if manifest.get("app_id") != APP_ID or manifest.get("pre_script") or manifest.get("post_script"):
                raise ValueError("Use the NanoU ARMv7 build ZIP.")
            settings = manifest["env"]
            password = getpass.getpass("NanoKVM web password: ")
            if not password:
                raise ValueError("The NanoKVM web password is required.")
            settings["NANOU_KVM_USER"]["value"] = args.kvm_user
            settings["NANOU_KVM_PASSWORD"]["value"] = password
            settings["NANOU_KVM_TLS_PIN"]["value"] = pin
            for option in settings.values():
                if option.get("default") and not option.get("value"):
                    option["value"] = option["default"]
            with subprocess.Popen(["ssh", "--", args.target, INSTALL], stdin=subprocess.PIPE) as process:
                with process.stdin as destination:
                    write_package(archive, entries, manifest, destination)
                if process.wait() != 0:
                    raise ValueError("The NanoKVM did not accept the installation.")
    except (OSError, KeyError, ValueError, zipfile.BadZipFile) as error:
        parser.exit(1, f"NanoU installation failed: {error}\n")
    print(f"Installed NanoU {manifest['version']}. Open Apps → NanoU on the device to pair.")


if __name__ == "__main__":
    main()
