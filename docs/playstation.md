# PlayStation 5

Rove finds a PS5 on your network, pairs with it once, and then streams straight from it.

## Set it up

1. On the PS5, open **Settings > System > Remote Play** and turn on **Enable Remote Play**.
2. To wake it from rest mode, open **Settings > System > Power Saving > Features Available in Rest Mode**, and turn on
   **Stay Connected to the Internet** and **Enable Turning On PS5 from Network**.
3. In Rove, choose the PS5 and sign in with the account that is signed in on it.
4. On the PS5, choose **Pair Device** in the Remote Play settings, and type the code into Rove.

Settings in Rove has a button to unpair it again.

## What works

- 1080p or 720p at 60 pictures a second, in H.265 on Apple devices and H.264 elsewhere
- The DualSense's buttons, sticks, touchpad press and vibration, or any other controller, a keyboard, or controls on the screen
- Waking it from rest mode, and putting it back
- Accounts with a PIN
- Friends, and the games that are installed. Games start from the console: Sony has no way to start them from outside.

## If Sony changes something

A PS5 only talks to apps that know a few values from Sony's own. Rove has them built in, in
[`values.json`](../crates/rove-playstation/src/values.json). If Sony changes one, you don't have to wait for a new version:
put the new one in a file called `playstation-values.json`, with only the fields that changed, and start Rove again.

```json
{ "clientType": "the new value" }
```

| Platform | Folder for the file |
| --- | --- |
| Mac | `~/Library/Containers/org.nativescript.rove/Data/Library/Application Support/org.nativescript.rove` |
| Linux | `~/.local/share/org.nativescript.rove` |
| Windows | `%LOCALAPPDATA%\Packages\<package>\LocalState` |
| iOS | `Documents`, in the app's container |
| Android | `files`, in the app's data. `adb shell run-as org.nativescript.rove` can write there. |
| HarmonyOS | `/data/app/el2/100/base/org.nativescript.rove/haps/entry/files` |
