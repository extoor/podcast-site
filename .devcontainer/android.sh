#!/bin/sh
# The Android tools for the site's app (Quasar Player, its own repository): a JDK, the Android
# SDK with its command-line tools, the emulator and one system image, and an emulator device
# (AVD) to test on without a window. Run by post-create.sh; safe to run again (what is there
# is kept). The SDK lives in $ANDROID_HOME (a volume of its own: devcontainer.json), so a
# rebuild of the container does not download it again.
set -eu

: "${ANDROID_HOME:=/opt/android-sdk}"
# The command-line tools, pinned: Google's SDK repository list
# (https://dl.google.com/android/repository/repository2-3.xml, cmdline-tools;24.0) gives the
# file and its SHA-1 (004febf4…69652); the SHA-256 below is of that same file.
TOOLS=commandlinetools-linux-17093898_latest.zip
TOOLS_SHA256=c71a5ad028f8cd0ed744b0876beb0007f93d082a7ba3e215685bb2b6420da9d3
# The system image the emulator runs: the newest stable Android, with Google APIs (it has a
# browser for the app's sign-in through the site), x86_64 (KVM).
IMAGE='system-images;android-37.2;google_apis;x86_64'
AVD=quasar-test

# JDK 21 (LTS) for Gradle and the Android Gradle plugin; acl for the KVM device below; fonttools
# cuts the fonts the app carries down to the characters it needs (tools/fonts.sh there)
sudo DEBIAN_FRONTEND=noninteractive apt-get install -y -q openjdk-21-jdk-headless acl fonttools

sudo mkdir -p "$ANDROID_HOME"
sudo chown vscode:vscode "$ANDROID_HOME"
if [ ! -x "$ANDROID_HOME/cmdline-tools/latest/bin/sdkmanager" ]; then
	tmp=$(mktemp -d)
	curl -fsSL -o "$tmp/$TOOLS" "https://dl.google.com/android/repository/$TOOLS"
	echo "$TOOLS_SHA256  $tmp/$TOOLS" | sha256sum -c -
	unzip -q "$tmp/$TOOLS" -d "$tmp"
	mkdir -p "$ANDROID_HOME/cmdline-tools"
	rm -rf "$ANDROID_HOME/cmdline-tools/latest"
	mv "$tmp/cmdline-tools" "$ANDROID_HOME/cmdline-tools/latest"
	rm -rf "$tmp"
fi
sdk="$ANDROID_HOME/cmdline-tools/latest/bin"

# sdkmanager is only a wrapper of the Android CLI now (`android sdk`), and the CLI sends usage
# data to Google unless told not to: `android` in /usr/local/bin (ahead of the SDK's own on
# PATH) adds --no-metrics, and ANDROID_CLI_BIN points sdkmanager and avdmanager to it. The
# CLI's own copy in ~/.android/bin updates itself.
printf '#!/bin/sh\nexec "%s/android" --no-metrics "$@"\n' "$sdk" | sudo tee /usr/local/bin/android >/dev/null
sudo chmod 755 /usr/local/bin/android
export ANDROID_CLI_BIN=/usr/local/bin/android

# The tools on PATH and the wrapper above for every shell, not only VS Code's (remoteEnv reaches
# only processes VS Code starts): profile.d for login shells, zshenv for every zsh.
env=/etc/profile.d/android-sdk.sh
printf '%s\n' \
	"# Written by .devcontainer/android.sh" \
	"export ANDROID_HOME=$ANDROID_HOME ANDROID_CLI_BIN=$ANDROID_CLI_BIN" \
	'case ":$PATH:" in *":$ANDROID_HOME/emulator:"*) ;; *)' \
	'	PATH="$PATH:$ANDROID_HOME/cmdline-tools/latest/bin:$ANDROID_HOME/platform-tools:$ANDROID_HOME/emulator" ;;' \
	'esac' | sudo tee "$env" >/dev/null
grep -qxF ". $env" /etc/zsh/zshenv || echo ". $env" | sudo tee -a /etc/zsh/zshenv >/dev/null

# The SDK's licenses (the Android SDK License and the others its packages come under) must be
# accepted before sdkmanager installs anything.
yes | "$sdk/sdkmanager" --licenses >/dev/null
# sdkmanager checks each package against the checksum in Google's repository list (over TLS).
"$sdk/sdkmanager" --install platform-tools emulator "$IMAGE" >/dev/null

# The NDK links the app's native library (the engine, Rust); its version is the app's. Without the
# app's clone beside this one yet: run this script again after cloning.
versions=$(dirname "$0")/../../quasar-player/gradle/libs.versions.toml
ndk=$(sed -n 's/^ndk = "\([0-9.]*\)"$/\1/p' "$versions" 2>/dev/null || true)
if [ -n "$ndk" ]; then
	"$sdk/sdkmanager" --install "ndk;$ndk" >/dev/null
else
	echo "android.sh: нет клона quasar-player рядом — NDK не поставлен" >&2
fi

# The emulator needs /dev/kvm; in this container it belongs to a group of the host's with no
# name here: an ACL for this user alone (not the device open to everyone).
if [ -e /dev/kvm ]; then
	sudo setfacl -m u:vscode:rw /dev/kvm
else
	echo "android.sh: нет /dev/kvm — эмулятор будет без ускорения" >&2
fi

# The test device: a Pixel-sized phone, no snapshot saved on exit (every run starts clean).
if ! "$sdk/avdmanager" list avd -c | grep -qx "$AVD"; then
	echo no | "$sdk/avdmanager" create avd -n "$AVD" -k "$IMAGE" -d pixel_8 >/dev/null
fi
echo "android.sh: SDK — $ANDROID_HOME, эмулятор — $AVD ($IMAGE)"
