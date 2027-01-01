# Development

The app is NativeScript (Vue and MasonKit). The protocols are written in Rust.

## Layout

| Path | |
| --- | --- |
| `apps/rove/` | The app. `src/lib/stream.ts` runs a stream. |
| `packages/rove-native/` | The NativeScript plugin that loads the Rust core. |
| `crates/rove-core/` | Types and the `Session` trait that every backend shares. |
| `crates/rove-xbox/` | Xbox: sign-in, consoles, signalling, and the data channel protocol. |
| `crates/rove-playstation/` | PlayStation: finding consoles, pairing, streaming, and passing the stream to the app. |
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

## Without the app

`rove-cli` talks to a real Xbox:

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

## Without an Xbox

`fake-xbox` stands in for Microsoft's services and a console. It streams a test picture and prints the input it gets. It
needs ffmpeg:

```bash
cargo run --release -p fake-xbox
cargo run --release -p fake-xbox -- 127.0.0.1 7780 120 2560x1440    # address, port, frames per second, size
```

| Variable | |
| --- | --- |
| `FAKE_GAMES=200` | Adds that many games |
| `FAKE_IDLE=20` | Ends a stream after 20 seconds without input. A console does it after 57. |

### Point the app at it

Development builds of the app read two settings:

| Setting | |
| --- | --- |
| `ROVE_SERVICES` | The address of `fake-xbox` |
| `ROVE_AUTOPLAY` | `1` signs in and starts streaming, `list` stops at the list of consoles |

Devices other than the iOS simulator need `fake-xbox` to listen on the computer's own address, here `192.168.0.2`.

**iOS simulator:**

```bash
SIMCTL_CHILD_ROVE_SERVICES=http://127.0.0.1:7780 SIMCTL_CHILD_ROVE_AUTOPLAY=1 \
  xcrun simctl launch booted org.nativescript.rove
```

**Android:**

```bash
adb shell setprop debug.rove.services http://192.168.0.2:7780
adb shell setprop debug.rove.autoplay 1
```

**Windows, Linux and HarmonyOS** read `development.json`:

```json
{ "ROVE_SERVICES": "http://192.168.0.2:7780", "ROVE_AUTOPLAY": "1" }
```

It belongs in the app's documents folder. On Linux that is `~/.local/share/org.nativescript.rove`, and for an app from
`ns build windows` it is `%LOCALAPPDATA%\Packages\<package>\LocalState`.

## Logs

On Windows and Linux the core prints its warnings to stderr. `ROVE_LOG=debug` adds every request and its status.

## Tests

`cargo test --workspace` runs the client against `fake-xbox`, including packet loss.
