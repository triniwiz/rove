# Building

`npm run native <platform>` in `apps/rove` downloads the core, so this is only for changing the Rust code, or for a
platform without a download.

## What you need

[Rust](https://rustup.rs) 1.89 or newer, [Node.js](https://nodejs.org), and:

| Platform | Tools |
| --- | --- |
| iOS, Mac Catalyst | Xcode |
| Android | Android SDK and NDK, in `ANDROID_HOME` |
| HarmonyOS | DevEco Studio, or `OHOS_NATIVE` set to the SDK's `native` folder |
| Windows, Xbox | Visual Studio's C++ tools, Git Bash, and NASM or `AWS_LC_SYS_PREBUILT_NASM=1` |
| Linux | A C compiler |

## Build the core

**iOS and Mac Catalyst**, on a Mac:

```bash
rustup target add aarch64-apple-ios aarch64-apple-ios-sim x86_64-apple-ios aarch64-apple-ios-macabi
scripts/build-ios.sh
```

**Android:**

```bash
rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android
scripts/build-android.sh
```

**HarmonyOS**, on a Mac. Emulators on Intel need `x64`:

```bash
rustup target add aarch64-unknown-linux-ohos x86_64-unknown-linux-ohos
scripts/build-harmonyos.sh arm64
```

**Windows, Xbox and Linux**, each on its own system. Xbox builds on Windows:

```bash
scripts/build-napi.sh           # Windows or Linux
scripts/build-napi.sh xbox
```

## Run the app

```bash
cd apps/rove
npm install --force
npm run ios                     # or android, windows, linux, harmonyos
```

### Mac Catalyst

The NativeScript CLI can't build for Catalyst, so this script has it prepare the project and leaves the build to Xcode:

```bash
scripts/run-catalyst.sh
```

### HarmonyOS

It needs a device or emulator that decodes H.264. The result is unsigned; open `apps/rove/platforms/harmonyos` in DevEco
Studio to sign it.

## Vendored packages

`vendor/` holds a build of `@nativescript/canvas-gamepad` with vibration, until a release has it.
