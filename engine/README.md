# Engine

| Crate | Contents |
|---|---|
| `core` | Sparse tiled layers, copy-on-write undo, grid geometry, selection, fill, PSD writing |
| `brush` | Smoothing, pressure or speed width, stroke merge, eraser |
| `analysis` | L* and Rec.601 values, blur, equal and Otsu groups, outlines, shape filters, colour groups (CPU) |
| `render` | wgpu: value and blur passes, live stroke stamping, compositing |
| `studio` | Settings, document and stroke shared by every front end; saving, backup, study sheet |
| `ffi` | C interface for the iPad app (`ffi/include/gs.h`) |
| `android` | JNI interface for the Android app |
| `preview` | Mouse-driven desktop harness, not the product UI |

```
cargo test
cargo run --release -p gs-preview -- photo.jpg
cargo run --release -p gs-analysis --example timing
cargo run --release -p gs-render --example timing
```

Analysis is written from published methods only.

The GPU tests need a real GPU. Undo, documents and stroke commits stay on the CPU.

The iPad app is in `../app/iosApp`. Xcode builds the engine itself and needs `rustup` with the `aarch64-apple-ios` target.

The Android app is in `../app/androidApp`. It needs the Android SDK, NDK 30.0.16248370 and the `aarch64-linux-android` target:

```
cd ../app/androidApp && JAVA_HOME="/Applications/Android Studio.app/Contents/jbr/Contents/Home" ./gradlew assembleRelease
```
