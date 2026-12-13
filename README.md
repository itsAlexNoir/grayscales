# grayscales

A drawing study app for iPad, Android and Mac. Take a reference photo, reduce it to a few clear values, lay a grid over it and draw on top.

Everything runs on the device. There are no accounts and no servers.

![The same picture as a colour photo, three value groups, a six-group sepia study with a labelled grid, and value outlines](assets/views.png)

*Colour, three values, six values in sepia with a labelled grid, and outlines, rendered from the engine's synthetic test image.*

> **Status:** early development. There is no store release, so you build it yourself. See [what has been tested](#what-has-been-tested).

## Features

**Value study**

- View the photo in colour, in gray, grouped into values or grouped into colours
- Fit the groups to the photo or space them equally, and simplify the shapes
- Shape edges that are soft, hard, curved or blocky
- Move the borders between values by hand, with a histogram as a guide
- Highlight one value, make it blink or show it alone
- Palettes: grays, sepia, cool and hues
- Outlines over the picture, on their own or inverted, with adjustable width
- Brightness, contrast and saturation
- Eyedropper that reports the colour, lightness and value group of a point
- Blur or remove the background, around a subject found by the system or around the points you tap
- Study sheet with the photo, a notan, three values and six values on one page

**Planning a study**

- Choose what you work in (watercolour, pencil, charcoal, acrylic or markers) to start each project from settings that suit it
- Get a step plan: one value at a time, light to dark or dark to light, with steps to tick off and a sheet to print
- Keep your white paper: see which areas and small highlights to leave unpainted
- Work on toned paper: darks first, then white chalk
- Compare four value sketches with different crops, and keep the one you like
- See which edges are firm, soft or lost, and what is warm or cool
- Time a study, or wait out drying (the timers sound only while the app is open)

**Your materials**

- Add your markers, pencils and paints from a photo of their swatches
- See a picture with only those, or with the best 3, 6 or 12
- Get marker coats, a pencil or charcoal value scale, and paint mixes (a rough first guess, so try a swatch)
- See what your set cannot reach

**Paper and canvas**

- Crop to A5 to A3, 24 x 32 cm, 30 x 40 cm, square or your own size, with a margin for masking tape
- Print the outlines at real size on A4 pages that join up, to transfer them; pale or mirrored if you like

**Camera and checking**

- See the camera live in values and start a project from what you see
- Check a painting done by hand: photograph it, mark the paper's corners, and see where it is too light or too dark compared with the reference
- Lay the picture over the camera to trace onto paper, with the device on a stand
- Anchor the picture to a table with AR (ARKit or ARCore), using the four corners of the paper
- Print corner markers that help AR hold on to blank paper

**Grid**

- Set columns and rows, or use square cells
- With a paper size chosen, give the squares their side in centimetres
- Diagonals, cell labels, line colour, thickness and opacity
- Focus on one cell, hide the others and step between cells

**Drawing**

- Ink, pencil, marker and airbrush, with width from pen pressure or drawing speed
- Solid, dashed and dotted strokes, smoothing, straight lines and mirroring
- Layers with opacity, blend modes, clipping and locking
- Selection that you can move, scale, turn or delete, and fill inside your lines
- Pinch to zoom and rotate; tap with two fingers to undo and three to redo
- Once a pen has been used, fingers no longer draw, or set fingers to move the view

**Projects**

- The app opens on your last project, shown half in colour and half in values, with the others below it
- Start from your photo library, a file, the camera or a blank page
- Each project is saved as you work
- Give a project a title, description, status, collection, time worked and progress photos
- Flip the picture to check your drawing, or crop it into a new project
- Share it as PNG, JPEG or layered PSD, or as an A4, A3 or Letter PDF with the grid cell size in centimetres
- Back up every project to one file, and restore it
- Full screen, and an option to keep the screen on
- English and Spanish

## How it is built

A shared Rust engine does the image analysis, brush work and GPU rendering with [wgpu](https://wgpu.rs), using Metal on iPad and Mac, and Vulkan on Android. Each platform has a thin native interface on top.

| Folder | Contents |
|---|---|
| [`engine/`](engine/README.md) | Rust workspace shared by the apps, plus a desktop preview |
| `app/iosApp/` | iPad app: SwiftUI, with the engine drawing into a Metal layer. The Mac app is built from the same code with Mac Catalyst |
| `app/androidApp/` | Android app: Jetpack Compose, with the engine drawing into a surface |

## Building

You need a recent stable [Rust](https://rustup.rs) toolchain. The steps below have only been run on macOS.

```sh
git clone https://github.com/itsAlexNoir/grayscales.git
cd grayscales
```

### Desktop preview

The quickest way to try the engine. It is a mouse-driven test harness without the full interface.

```sh
cd engine
cargo run --release -p gs-preview -- path/to/photo.jpg
```

Leave out the path to use the built-in test image. The keyboard controls are printed when it starts.

### iPad

Requires Xcode and iPadOS 17 or later.

```sh
rustup target add aarch64-apple-ios
open app/iosApp/Grayscales.xcodeproj
```

In Xcode, choose your team under **Signing & Capabilities** (change the bundle identifier if it is taken), select your iPad and press Run. Xcode builds the engine as part of the build.

The iOS Simulator shows the interface but cannot draw the canvas, so use a real iPad.

### Mac

Requires Xcode and a Mac with Apple silicon, on macOS 14 or later.

```sh
rustup target add aarch64-apple-ios-macabi
scripts/install_mac.sh
```

This builds the app, signs it for your Mac only and puts it in `~/Applications`. No Apple account is needed. Projects are kept in `~/Library/Application Support/dev.grayscales.app/`, so installing again keeps them.

- Draw with the mouse or trackpad. Scroll to move the view, pinch or hold Command and scroll to zoom, and twist on the trackpad to turn it.
- Drop a picture on the canvas to start a project from it.
- To bring projects from the iPad, back them up there and restore the file on the Mac.
- AR tracing is not available, since Macs do not support it.
- macOS may ask for camera access again after you reinstall.

### Android

Requires Android 10 or later on an arm64 device, the Android SDK with NDK 30.0.16248370, and a JDK such as the one bundled with Android Studio.

```sh
rustup target add aarch64-linux-android
export ANDROID_HOME="$HOME/Library/Android/sdk"
export JAVA_HOME="/Applications/Android Studio.app/Contents/jbr/Contents/Home"
cd app/androidApp
./gradlew assembleRelease
adb install app/build/outputs/apk/release/app-release.apk
```

Gradle builds the engine as part of the build. The release APK is signed with the debug key, which is enough for your own devices but not for a store.

## Tests

```sh
scripts/check.sh
```

It runs the engine's tests, including the memory, speed and brush checks, then builds the iPad, Mac and Android apps, lints the Android one, and checks their size and translations. The rendering tests need a real GPU.

## What has been tested

- The engine has automated tests, and both apps build.
- The iPad app runs on an iPad Air (3rd generation), the Mac app on Apple silicon, and the Android app on a Galaxy S24 and in an emulator. Not every feature has been tried by hand, and the newest ones mostly in the emulator only.
- Step plans, materials and paper sizes have not been tried on real paintings, swatches or printed sheets.
- Memory on the iPad with 8 layers: about 290 MB just after opening, against a target of 300 MB. It has not been measured after a long drawing session.
- Pen latency has not been measured.

## Privacy

Pictures and drawings stay on the device ([details](PRIVACY.md)). On Android, the subject finder's model is downloaded by Google Play services, and Google's ML Kit and ARCore libraries need the internet permission and may send usage diagnostics to Google. The system's own device backup may include your projects if you have it turned on.

## Licence

[MIT](LICENSE)
