<img src="apps/rove/App_Resources/Linux/icon.png" width="128" alt="Rove's icon">

# Rove

A remote play client. The app is NativeScript (Vue and MasonKit), and the protocols are written in Rust.

| Source | Status |
| --- | --- |
| Xbox | In progress |
| PlayStation, PC, Switch | Planned |

Rove runs on iOS, Android, Mac Catalyst, Windows, Linux and HarmonyOS. It streams at up to 1440p, lists the account's
friends and the console's games, starts games, and reconnects by itself after short network drops. A keyboard
works as a controller everywhere but on Android and HarmonyOS, on a Mac the mouse too, and phones get controls on screen.

| | | |
| --- | --- | --- |
| ![The list of consoles](docs/screenshots/consoles.png) | ![The games on a console](docs/screenshots/games.png) | ![The menu over a stream](docs/screenshots/stream.png) |

## Layout

| Path | |
| --- | --- |
| `apps/rove/` | The app. `src/lib/stream.ts` runs a stream. |
| `packages/rove-native/` | The NativeScript plugin that loads the Rust core. |
| `crates/rove-core/` | Types and the `Session` trait that every backend shares. |
| `crates/rove-xbox/` | Xbox: sign-in, consoles, signalling, and the data channel protocol. |
| `crates/rove-bridge/` | The core as the app sees it: `call` and `request`, which pass JSON. |
| `crates/rove-napi/` | The bridge as `rove.node`, for Windows, Linux, Xbox and HarmonyOS. |
| `crates/rove-cli/` | `rove`, for trying a backend without the app. |
| `crates/fake-xbox/` | A stand-in for Microsoft's services and a console. |
| `crates/vendor/napi-sys/` | From NativeScript/canvas: finds Node-API in the NativeScript runtime on Windows and HarmonyOS. |

## How an Xbox stream works

1. Rust signs in, wakes the console and exchanges WebRTC descriptions with it.
2. `@triniwiz/nativescript-webrtc` carries the stream, decodes and shows the video, and plays the audio.
3. `@nativescript/canvas-gamepad` reads controllers. Rust turns their state into the console's format,
   and the app sends that over a data channel. The console's rumble comes back the same way.

Video and audio never pass through JavaScript or the bridge. The command-line client uses str0m in
place of the WebRTC plugin, so it runs without NativeScript.

Rove uses the same service as xbox.com's own player. Microsoft doesn't offer it to other apps, so it could
stop working at any time.

## Building

The core is Rust, so you need [Rust](https://rustup.rs) 1.89 or newer, Node.js with npm, and for each platform:

| Platform | Also needed | Rust targets |
| --- | --- | --- |
| iOS, Mac Catalyst | Xcode | `rustup target add aarch64-apple-ios aarch64-apple-ios-sim x86_64-apple-ios aarch64-apple-ios-macabi` |
| Android | Android SDK and NDK, in `ANDROID_HOME` | `rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android` |
| HarmonyOS | DevEco Studio, or `OHOS_NATIVE` set to the SDK's `native` folder | `rustup target add aarch64-unknown-linux-ohos x86_64-unknown-linux-ohos` |
| Windows, Xbox | Visual Studio's C++ tools, Git Bash, and NASM or `AWS_LC_SYS_PREBUILT_NASM=1` | The default one |
| Linux | A C compiler | The default one |

Then build the native library for the platform the app runs on:

```bash
scripts/build-ios.sh        # on macOS
scripts/build-android.sh    # needs the Android NDK
scripts/build-harmonyos.sh  # on macOS with DevEco Studio; `x64` as argument for emulators on Intel
scripts/build-napi.sh       # on Windows or Linux, for that platform; `xbox` as argument on Windows
cd apps/rove && npm install --force && npm run ios
```

On a Mac, `scripts/run-catalyst.sh` builds the same app for Mac Catalyst and opens it. The NativeScript
CLI can't build for Catalyst, so the script has it prepare the project and leaves the build to Xcode.

HarmonyOS needs a device or emulator that decodes H.264. The result is unsigned; `apps/rove/platforms/harmonyos` opens in DevEco Studio to sign it.

`vendor/` holds a build of `@nativescript/canvas-gamepad` with vibration, until a release has it.

## Controls

Holding View and Menu for a second opens Rove's menu during a stream, and so does Escape. Pressing them together
for less than that is the Xbox button, for systems that keep the real one to themselves. macOS 26 does, unless
Rove is under Home Button Overrides in System Settings > Game Controllers. The menu has an Xbox button too. It
also changes the volume, types into a text box that is open on the console, and turns the console off.

On a Mac, clicking the picture captures the mouse: it moves the right stick, and its buttons are the triggers
and the right stick's press. Escape lets go of it. On Android and HarmonyOS, Back opens and closes the menu. On a touch screen, controls appear when no controller is
connected.

Controllers and the keyboard move through every screen. Settings changes the keys, the buttons and the mouse's speed. The microphone is off by default.

## Trying it

With an Xbox (turn on Settings > Devices & connections > Remote features first):

```bash
cargo run --release -p rove-cli -- xbox login
cargo run --release -p rove-cli -- xbox consoles
cargo run --release -p rove-cli -- xbox friends
cargo run --release -p rove-cli -- xbox games <console id>
cargo run --release -p rove-cli -- xbox launch <console id> <game id>    # starts it on the console
cargo run --release -p rove-cli -- xbox type <console id> <text>          # into the open text box
cargo run --release -p rove-cli -- xbox off <console id>
cargo run --release -p rove-cli -- xbox stream <console id>    # needs ffplay
```

Without one, `fake-xbox` streams a test picture and prints the input it gets. It needs ffmpeg:

```bash
cargo run --release -p fake-xbox    # or: ... -- 127.0.0.1 7780 120 2560x1440, for 120 fps at 1440p
SIMCTL_CHILD_ROVE_SERVICES=http://127.0.0.1:7780 SIMCTL_CHILD_ROVE_AUTOPLAY=1 \
  xcrun simctl launch booted org.nativescript.rove
```

With `ROVE_AUTOPLAY=1` the app signs in there and starts streaming by itself; with `list` it stops at
the list of consoles. `FAKE_GAMES=200` gives `fake-xbox` that many more games. Like a console, it
ends a stream that gets no input for 57 seconds; `FAKE_IDLE=20` makes that 20. Both ROVE variables only work in development builds. On Android they are system
properties, and `fake-xbox` has to listen on the computer's own address:

```bash
adb shell setprop debug.rove.services http://192.168.0.2:7780
adb shell setprop debug.rove.autoplay 1
```

On Windows, Linux and HarmonyOS they are in `development.json`, in the app's documents folder. For an app from
`ns build windows` that is `%LOCALAPPDATA%\Packages\<package>\LocalState`, and on Linux
`~/.local/share/org.nativescript.rove`:

```json
{ "ROVE_SERVICES": "http://192.168.0.2:7780", "ROVE_AUTOPLAY": "1" }
```

On Windows and Linux the core prints its warnings to stderr. `ROVE_LOG=debug` adds every request and its status.

`cargo test --workspace` runs the client against the same stand-in, including packet loss.

## License

[MIT](LICENSE). `crates/vendor/napi-sys` (MIT) and `vendor/` (Apache-2.0) keep their own licenses.

Rove isn't affiliated with or endorsed by Microsoft. Xbox is a trademark of Microsoft.
