<p align="center">
  <img src="apps/rove/App_Resources/Linux/icon.png" width="128" alt="Rove's icon">
</p>

<h1 align="center">Rove</h1>

<p align="center">Play your Xbox from your phone, tablet or computer.</p>

<p align="center">
  <img src="docs/screenshots/consoles.png" width="49%" alt="The list of consoles">
  <img src="docs/screenshots/games.png" width="49%" alt="The games on a console">
</p>
<p align="center">
  <img src="docs/screenshots/stream.png" width="99%" alt="The menu over a stream">
</p>

## What it does

- **Streams** your own console at up to 1440p, and reconnects after short network drops
- **Wakes** a console that's in standby, and turns it off when you're done
- **Starts games** from a list you can search
- **Shows friends** who are online and what they're playing
- **Plays with** a controller and its rumble, a keyboard, a mouse or controls on the screen

Rove runs on iOS, Android, macOS, Windows, Linux and HarmonyOS.

| Play from | |
| --- | --- |
| Xbox | Works. Cloud gaming doesn't yet. |
| PlayStation 5 | In progress. The code is here, but it doesn't work from a download yet. |
| PC, Switch | Planned |

## Get started

1. On the Xbox, turn on **Settings > Devices & connections > Remote features**.
2. Install [Node.js](https://nodejs.org) and [set up NativeScript](https://docs.nativescript.org/setup/) for your platform.
3. Get Rove and run it, here on iOS:

```bash
git clone https://github.com/triniwiz/rove.git
cd rove/apps/rove
npm install --force
npm run native ios
npm run ios
```

Use `android`, `windows`, `linux` or `harmonyos` in place of `ios` for the others. `npm run native` downloads Rove's Rust
core, so you don't need Rust. For Mac Catalyst, download `ios` and use [its own script](docs/building.md#mac-catalyst).

## Controls

| | |
| --- | --- |
| **Open Rove's menu** | Escape, hold View and Menu for a second, or Back on Android and HarmonyOS |
| **Press the Xbox button** | View and Menu together, or the button in the menu |
| **Use the mouse** (Mac) | Click the picture to capture it, Escape to let go |

The menu also has the volume, the microphone, typing on the console and turning it off. Keys, buttons and mouse speed can
be changed in Settings. A keyboard doesn't work as a controller on Android and HarmonyOS yet.

If macOS 26 keeps the Xbox button for itself, add Rove under **System Settings > Game Controllers > Home Button Overrides**.

## Contributing

- [Building](docs/building.md): the core from source, and each platform's tools
- [Development](docs/development.md): how the code is laid out, how a stream works, and testing without an Xbox

## Good to know

Rove uses the same service as xbox.com's own player. Microsoft doesn't offer it to other apps, so it could stop working
at any time. Rove isn't affiliated with or endorsed by Microsoft or Sony. Xbox is a trademark of Microsoft, and PlayStation is a
trademark of Sony Interactive Entertainment.

## License

[MIT](LICENSE). `crates/vendor/napi-sys` (MIT) and `vendor/` (Apache-2.0) keep their own licenses.
