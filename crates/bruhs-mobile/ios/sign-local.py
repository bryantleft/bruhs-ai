"""Sign the local device build with an installed development profile and identity."""
import datetime
import fnmatch
import hashlib
import os
from pathlib import Path
import plistlib
import re
import shutil
import subprocess
import sys
import tempfile

bundle = Path(sys.argv[1])
bundle_id = plistlib.loads((bundle / "Info.plist").read_bytes())["CFBundleIdentifier"]
identities = subprocess.check_output(["security", "find-identity", "-v", "-p", "codesigning"], text=True)
available = set(re.findall(r"\b[A-Fa-f0-9]{40}\b", identities.upper()))
directory = Path.home() / "Library"
root = os.environ.get("BRUHS_MOBILE_PROFILE")
profiles = [Path(root)] if root else sorted(
    p for location in ["Developer/Xcode/UserData/Provisioning Profiles", "MobileDevice/Provisioning Profiles"]
    for p in (directory / location).glob("*.mobileprovision")
)
matches = []
for profile in profiles:
    result = subprocess.run(["security", "cms", "-D", "-i", str(profile)], capture_output=True)
    if result.returncode:
        continue
    contents = plistlib.loads(result.stdout)
    ent = contents["Entitlements"]
    prefix, pattern = ent["application-identifier"].split(".", 1)
    if contents["ExpirationDate"] <= datetime.datetime.now(datetime.timezone.utc).replace(tzinfo=None):
        continue
    if not ent.get("get-task-allow") or not fnmatch.fnmatchcase(bundle_id, pattern):
        continue
    for cert in contents.get("DeveloperCertificates", []):
        fingerprint = hashlib.sha1(cert).hexdigest().upper()
        if fingerprint in available:
            matches.append((pattern == bundle_id, contents["ExpirationDate"], profile, prefix, fingerprint, ent))

if not matches:
    sys.exit("No installed development profile and signing identity match " + bundle_id)
_, _, profile, prefix, identity, ent = max(matches, key=lambda candidate: candidate[:2])
app_id = prefix + "." + bundle_id
permissions = {"application-identifier": app_id, "get-task-allow": True, "keychain-access-groups": [app_id]}
if "com.apple.developer.team-identifier" in ent:
    permissions["com.apple.developer.team-identifier"] = ent["com.apple.developer.team-identifier"]
shutil.copy2(profile, bundle / "embedded.mobileprovision")
with tempfile.NamedTemporaryFile() as output:
    plistlib.dump(permissions, output)
    output.flush()
    subprocess.run(["codesign", "--force", "--sign", identity, "--entitlements", output.name, str(bundle)], check=True)
subprocess.run(["codesign", "--verify", "--strict", str(bundle)], check=True)
