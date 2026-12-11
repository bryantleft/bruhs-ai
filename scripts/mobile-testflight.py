#!/usr/bin/env python3
"""Prepare an existing Rust device archive and export or upload an internal TestFlight build."""
import argparse
import json
import os
from pathlib import Path
import plistlib
import re
import shutil
import subprocess
import tempfile


def output(*args):
    return subprocess.check_output(args, text=True).strip()


def verify_symbols(archive, bundle, executable):
    symbols = archive / "dSYMs" / (bundle.name + ".dSYM") / "Contents/Resources/DWARF" / executable
    def uuids(path):
        dump = output("xcrun", "dwarfdump", "--uuid", path)
        return set(re.findall(r"^UUID: ([A-Fa-f0-9-]+) \(([^)]+)\)", dump, re.M))

    binary = uuids(bundle / executable)
    if not binary or binary != uuids(symbols):
        raise ValueError("Crash symbols must match every executable UUID in the archive")
    sections = output("xcrun", "dwarfdump", "--show-section-sizes", symbols)
    if not re.search(r"^__debug_line\s+[1-9]\d* ", sections, re.M):
        raise ValueError("Crash symbols are missing source line information")


def compile_icons(bundle, temp):
    catalog = temp / "Assets.xcassets"
    icon = catalog / "AppIcon.appiconset"
    icon.mkdir(parents=True)
    (catalog / "Contents.json").write_text(json.dumps({"info": {"version": 1, "author": "xcode"}}))
    (icon / "Contents.json").write_text(json.dumps({
        "images": [{"filename": "Bruhs.png", "idiom": "universal", "platform": "ios", "size": "1024x1024"}],
        "info": {"version": 1, "author": "xcode"},
    }))
    source = Path(__file__).resolve().parents[1] / "packaging/macos/AppIcon.svg"
    subprocess.run(["magick", "-background", "#141210", "-size", "1024x1024", str(source),
                    "-alpha", "remove", "-alpha", "off", "PNG24:" + str(icon / "Bruhs.png")], check=True)
    partial = temp / "Assets.plist"
    subprocess.run(["xcrun", "actool", str(catalog), "--compile", str(bundle),
                    "--platform", "iphoneos", "--minimum-deployment-target", "15.0",
                    "--target-device", "iphone", "--target-device", "ipad", "--app-icon", "AppIcon",
                    "--output-format", "human-readable-text",
                    "--output-partial-info-plist", str(partial)], check=True)
    return plistlib.loads(partial.read_bytes())


def prepare_archive(archive, temp, build):
    archive_info = plistlib.loads((archive / "Info.plist").read_bytes())
    properties = archive_info["ApplicationProperties"]
    bundle = archive / "Products" / properties["ApplicationPath"]
    info_file = bundle / "Info.plist"
    info = plistlib.loads(info_file.read_bytes())
    if info["CFBundleIdentifier"] != "dev.bruhs.mobile":
        raise ValueError("Expected the Bruhs device archive")
    verify_symbols(archive, bundle, info["CFBundleExecutable"])
    profile_file = temp / "archive.mobileprovision"
    shutil.copy2(bundle / "embedded.mobileprovision", profile_file)
    profile = plistlib.loads(subprocess.check_output(["security", "cms", "-D", "-i", profile_file]))
    team, = profile["TeamIdentifier"]
    info.update(compile_icons(bundle, temp))
    capabilities = info.setdefault("UIRequiredDeviceCapabilities", [])
    if "arm64" not in capabilities:
        capabilities.append("arm64")
    if build:
        info["CFBundleVersion"] = build
    symbol_info = archive / "dSYMs" / (bundle.name + ".dSYM") / "Contents/Info.plist"
    symbol_properties = plistlib.loads(symbol_info.read_bytes())
    symbol_properties.update(CFBundleIdentifier="com.apple.xcode.dsym." + info["CFBundleIdentifier"],
                             CFBundleVersion=info["CFBundleVersion"],
                             CFBundleShortVersionString=info["CFBundleShortVersionString"])
    symbol_info.write_bytes(plistlib.dumps(symbol_properties))
    sdk = output("xcrun", "--sdk", "iphoneos", "--show-sdk-version")
    sdk_build = output("xcrun", "--sdk", "iphoneos", "--show-sdk-build-version")
    version, build_line = output("xcodebuild", "-version").splitlines()
    major, minor, *patch = version.split()[-1].split(".")
    info.update(CFBundleSupportedPlatforms=["iPhoneOS"], DTPlatformName="iphoneos",
                DTPlatformBuild=sdk_build, DTPlatformVersion=sdk, DTSDKBuild=sdk_build,
                DTSDKName="iphoneos" + sdk, DTXcode=major.zfill(2) + minor + (patch or ["0"])[0],
                DTXcodeBuild=build_line.split()[-1], BuildMachineOSBuild=output("sw_vers", "-buildVersion"))
    info_file.write_bytes(plistlib.dumps(info))
    properties.update(Team=team, CFBundleVersion=info["CFBundleVersion"])
    (archive / "Info.plist").write_bytes(plistlib.dumps(archive_info))
    # Keep the input archive intact. Xcode then re-signs this copy for distribution.
    subprocess.run(["python3", Path(__file__).resolve().parents[1] / "crates/bruhs-mobile/ios/sign-local.py",
                    bundle], env=dict(os.environ, BRUHS_MOBILE_PROFILE=str(profile_file)), check=True)
    return team


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archive", type=Path)
    parser.add_argument("export_dir", type=Path)
    parser.add_argument("--upload", action="store_true")
    parser.add_argument("--build-number")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="bruhs-testflight-") as directory:
        temp = Path(directory)
        archive = temp / "Bruhs.xcarchive"
        shutil.copytree(args.archive, archive, symlinks=True)
        team = prepare_archive(archive, temp, args.build_number)
        options = temp / "ExportOptions.plist"
        options.write_bytes(plistlib.dumps(dict(method="app-store-connect", signingStyle="automatic",
            teamID=team, destination="upload" if args.upload else "export", testFlightInternalTestingOnly=True,
            uploadSymbols=True, manageAppVersionAndBuildNumber=False)))
        command = ["xcodebuild", "-exportArchive", "-archivePath", str(archive), "-exportPath",
                   str(args.export_dir.resolve()), "-exportOptionsPlist", str(options), "-allowProvisioningUpdates"]
        for flag, variable in [("-authenticationKeyPath", "ASC_KEY_PATH"), ("-authenticationKeyID", "ASC_KEY_ID"),
                               ("-authenticationKeyIssuerID", "ASC_ISSUER_ID")]:
            if variable in os.environ:
                command.extend([flag, os.environ[variable]])
        raise SystemExit(subprocess.run(command).returncode)


if __name__ == "__main__":
    main()
