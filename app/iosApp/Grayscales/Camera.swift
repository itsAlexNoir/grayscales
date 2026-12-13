import AVFoundation
import SwiftUI

/// The back camera, running while a screen that uses it is up.
final class Camera: NSObject, ObservableObject, AVCaptureVideoDataOutputSampleBufferDelegate {
    let session = AVCaptureSession()
    private let queue = DispatchQueue(label: "camera")
    private var device: AVCaptureDevice?
    private var rotation: AVCaptureDevice.RotationCoordinator?
    private var turning: NSKeyValueObservation?
    private let output = AVCaptureVideoDataOutput()

    /// The latest frame in values, and as the camera gave it.
    @Published var shown: UIImage?
    private(set) var latest: (rgba: [UInt8], width: Int, height: Int)?
    @Published var denied = false

    private let lock = NSLock()
    private var chosen: (groups: UInt32, simplify: Float, lightness: Bool) = (3, 0.004, true)

    /// How the frames are turned into values.
    func choose(groups: Int, simplify: Double, lightness: Bool) {
        lock.lock()
        chosen = (UInt32(groups), Float(simplify), lightness)
        lock.unlock()
    }

    /// `filtering` hands every frame to the engine; without it only the preview runs.
    func start(filtering: Bool) {
        AVCaptureDevice.requestAccess(for: .video) { [weak self] allowed in
            guard let self else { return }
            guard allowed else {
                DispatchQueue.main.async { self.denied = true }
                return
            }
            self.queue.async { self.configure(filtering) }
        }
    }

    func stop() {
        queue.async { [session] in session.stopRunning() }
    }

    private static var device: AVCaptureDevice? {
        #if targetEnvironment(macCatalyst)
        // The built-in camera, or whichever one is plugged in.
        AVCaptureDevice.default(for: .video)
        #else
        AVCaptureDevice.default(.builtInWideAngleCamera, for: .video, position: .back)
        #endif
    }

    private func configure(_ filtering: Bool) {
        guard
            let device = Self.device,
            let input = try? AVCaptureDeviceInput(device: device)
        else {
            DispatchQueue.main.async { self.denied = true }
            return
        }
        self.device = device
        session.beginConfiguration()
        if session.canSetSessionPreset(.hd1280x720) { session.sessionPreset = .hd1280x720 }
        if session.inputs.isEmpty, session.canAddInput(input) { session.addInput(input) }
        if filtering, session.canAddOutput(output) {
            output.videoSettings = [
                kCVPixelBufferPixelFormatTypeKey as String: kCVPixelFormatType_32BGRA
            ]
            output.alwaysDiscardsLateVideoFrames = true
            output.setSampleBufferDelegate(self, queue: queue)
            session.addOutput(output)
        }
        session.commitConfiguration()
        session.startRunning()
    }

    /// Keeps frames upright however the iPad is held.
    private func upright(_ connection: AVCaptureConnection) {
        #if !targetEnvironment(macCatalyst)
        guard let device else { return }
        if rotation == nil {
            rotation = AVCaptureDevice.RotationCoordinator(device: device, previewLayer: nil)
        }
        let angle = rotation?.videoRotationAngleForHorizonLevelCapture ?? 0
        if connection.videoRotationAngle != angle, connection.isVideoRotationAngleSupported(angle) {
            connection.videoRotationAngle = angle
        }
        #endif
    }

    func captureOutput(
        _ output: AVCaptureOutput, didOutput sample: CMSampleBuffer, from connection: AVCaptureConnection
    ) {
        upright(connection)
        guard let buffer = CMSampleBufferGetImageBuffer(sample) else { return }
        CVPixelBufferLockBaseAddress(buffer, .readOnly)
        defer { CVPixelBufferUnlockBaseAddress(buffer, .readOnly) }
        guard let base = CVPixelBufferGetBaseAddress(buffer) else { return }
        let width = CVPixelBufferGetWidth(buffer)
        let height = CVPixelBufferGetHeight(buffer)
        let stride = CVPixelBufferGetBytesPerRow(buffer)
        var rgba = [UInt8](repeating: 255, count: width * height * 4)
        rgba.withUnsafeMutableBufferPointer { out in
            for y in 0..<height {
                let row = (base + y * stride).assumingMemoryBound(to: UInt8.self)
                for x in 0..<width {
                    let (i, o) = (x * 4, (y * width + x) * 4)
                    out[o] = row[i + 2]
                    out[o + 1] = row[i + 1]
                    out[o + 2] = row[i]
                }
            }
        }
        lock.lock()
        let how = chosen
        lock.unlock()
        var filtered = [UInt8](repeating: 0, count: rgba.count)
        gs_filter_frame(
            rgba, UInt32(width), UInt32(height), how.groups, how.simplify, how.lightness, &filtered)
        let image = Library.image(filtered, width: width, height: height)
        DispatchQueue.main.async {
            self.latest = (rgba, width, height)
            self.shown = image
        }
    }
}

/// The camera shown in values, to choose a subject before painting it.
struct LiveValues: View {
    @ObservedObject var model: Model
    @Environment(\.dismiss) private var dismiss
    @StateObject private var camera = Camera()
    @State private var groups = 3
    @State private var simplify = 0.004

    var body: some View {
        ZStack(alignment: .bottom) {
            Color.black.ignoresSafeArea()
            if let image = camera.shown {
                Image(uiImage: image).resizable().scaledToFit()
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
                    .accessibilityLabel("Camera in values")
            }
            VStack {
                if camera.denied { Text("No camera. Allow it in Settings.") }
                Stepper("\(groups) values", value: $groups, in: 2...12)
                LabeledContent("Simplify") { Slider(value: $simplify, in: 0...0.02) }
                HStack {
                    Button("Close") { dismiss() }
                    Spacer()
                    Button("Start a project") {
                        guard let frame = camera.latest,
                            let image = Library.image(
                                frame.rgba, width: frame.width, height: frame.height),
                            let photo = Photo(image: image)
                        else { return }
                        model.start(photo)
                        dismiss()
                    }
                    .buttonStyle(.borderedProminent)
                    .disabled(camera.shown == nil)
                }
            }
            .padding()
            .frame(maxWidth: 420)
            .background(.regularMaterial, in: RoundedRectangle(cornerRadius: 12))
            .padding()
        }
        .onAppear {
            groups = model.groups
            camera.choose(groups: groups, simplify: simplify, lightness: model.lightness)
            camera.start(filtering: true)
        }
        .onDisappear { camera.stop() }
        .onChange(of: groups) { _, _ in
            camera.choose(groups: groups, simplify: simplify, lightness: model.lightness)
        }
        .onChange(of: simplify) { _, _ in
            camera.choose(groups: groups, simplify: simplify, lightness: model.lightness)
        }
    }
}

/// The camera as it is, filling the screen.
private struct Preview: UIViewRepresentable {
    let session: AVCaptureSession

    final class View: UIView {
        override class var layerClass: AnyClass { AVCaptureVideoPreviewLayer.self }
        private var preview: AVCaptureVideoPreviewLayer? { layer as? AVCaptureVideoPreviewLayer }

        func show(_ session: AVCaptureSession) {
            preview?.session = session
            preview?.videoGravity = .resizeAspectFill
        }

        override func layoutSubviews() {
            super.layoutSubviews()
            #if !targetEnvironment(macCatalyst)
            guard let connection = preview?.connection,
                let orientation = window?.windowScene?.effectiveGeometry.interfaceOrientation
            else { return }
            let angle: CGFloat =
                switch orientation {
                case .landscapeRight: 0
                case .landscapeLeft: 180
                case .portraitUpsideDown: 270
                default: 90
                }
            if connection.isVideoRotationAngleSupported(angle) {
                connection.videoRotationAngle = angle
            }
            #endif
        }
    }

    func makeUIView(context: Context) -> View {
        let view = View()
        view.show(session)
        return view
    }

    func updateUIView(_ view: View, context: Context) { view.setNeedsLayout() }
}

/// The picture laid over the camera, to trace onto paper with the iPad held on
/// a stand. Nothing is tracked.
struct TraceView: View {
    let picture: UIImage
    @Environment(\.dismiss) private var dismiss
    @StateObject private var camera = Camera()
    @State private var opacity = 0.45
    @State private var locked = false
    @State private var anchoring = false
    @State private var scale = 1.0
    @State private var turn = Angle.zero
    @State private var shift = CGSize.zero
    @GestureState private var growing = 1.0
    @GestureState private var turning = Angle.zero
    @GestureState private var moving = CGSize.zero

    var body: some View {
        ZStack(alignment: .bottom) {
            Color.black.ignoresSafeArea()
            Preview(session: camera.session).ignoresSafeArea()
            Image(uiImage: picture).resizable().scaledToFit()
                .scaleEffect(scale * growing)
                .rotationEffect(turn + turning)
                .offset(x: shift.width + moving.width, y: shift.height + moving.height)
                .opacity(opacity)
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .contentShape(Rectangle())
                .gesture(adjust, including: locked ? .none : .all)
                .accessibilityLabel("Picture to trace")
            VStack {
                if camera.denied { Text("No camera. Allow it in Settings.") }
                LabeledContent("Opacity") { Slider(value: $opacity, in: 0.05...0.95) }
                HStack {
                    Button("Close") { dismiss() }
                    Spacer()
                    Toggle("Lock", isOn: $locked).toggleStyle(.button)
                    Spacer()
                    #if !targetEnvironment(macCatalyst)
                    if Anchoring.isSupported {
                        Button("Anchor to the table (AR)") { anchoring = true }
                    }
                    #endif
                }
            }
            .padding()
            .frame(maxWidth: 420)
            .background(.regularMaterial, in: RoundedRectangle(cornerRadius: 12))
            .padding()
        }
        .onAppear {
            UIApplication.shared.isIdleTimerDisabled = true
            camera.start(filtering: false)
        }
        .onDisappear { camera.stop() }
        #if !targetEnvironment(macCatalyst)
        // ARKit needs the camera to itself.
        .fullScreenCover(isPresented: $anchoring, onDismiss: { camera.start(filtering: false) }) {
            AnchoredTrace(picture: picture)
        }
        .onChange(of: anchoring) { _, on in if on { camera.stop() } }
        #endif
    }

    private var adjust: some Gesture {
        DragGesture()
            .updating($moving) { value, state, _ in state = value.translation }
            .onEnded { value in
                shift.width += value.translation.width
                shift.height += value.translation.height
            }
            .simultaneously(
                with: MagnifyGesture()
                    .updating($growing) { value, state, _ in state = value.magnification }
                    .onEnded { value in scale = min(max(scale * value.magnification, 0.1), 10) }
            )
            .simultaneously(
                with: RotateGesture()
                    .updating($turning) { value, state, _ in state = value.rotation }
                    .onEnded { value in turn += value.rotation }
            )
    }
}
