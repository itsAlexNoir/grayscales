// A Mac has no world tracking.
#if !targetEnvironment(macCatalyst)
import ARKit
import Combine
import RealityKit
import SwiftUI

/// The picture lying flat on a table. Tap the four corners of the paper,
/// clockwise from top left; then drag, pinch or twist to adjust, and lock.
final class Anchoring: NSObject, ObservableObject, UIGestureRecognizerDelegate {
    static var isSupported: Bool { ARWorldTrackingConfiguration.isSupported }

    let view = ARView(frame: .zero)
    @Published var message = String(localized: "Move the iPad slowly over the table")
    @Published var opacity = 0.45 { didSet { paint() } }
    @Published var locked = false

    private var texture: TextureResource?
    private var aspect: Float = 1
    private var corners: [SIMD3<Float>] = []
    private var dots: [AnchorEntity] = []
    private var anchor: AnchorEntity?
    private var plane: ModelEntity?
    /// Width of the picture in metres, and its turn about the vertical.
    private var width: Float = 0.2
    private var turn: Float = 0

    func start(_ picture: UIImage) {
        if let image = picture.cgImage {
            aspect = Float(image.height) / Float(image.width)
            texture = try? TextureResource.generate(from: image, options: .init(semantic: .color))
        }
        let configuration = ARWorldTrackingConfiguration()
        configuration.planeDetection = [.horizontal]
        view.session.run(configuration)
        let gestures: [UIGestureRecognizer] = [
            UITapGestureRecognizer(target: self, action: #selector(tap)),
            UIPanGestureRecognizer(target: self, action: #selector(pan)),
            UIPinchGestureRecognizer(target: self, action: #selector(pinch)),
            UIRotationGestureRecognizer(target: self, action: #selector(rotate)),
        ]
        for gesture in gestures {
            gesture.delegate = self
            view.addGestureRecognizer(gesture)
        }
        message = String(localized: "Tap corner 1 of the paper, clockwise from top left")
    }

    func stop() { view.session.pause() }

    func gestureRecognizer(
        _ a: UIGestureRecognizer, shouldRecognizeSimultaneouslyWith b: UIGestureRecognizer
    ) -> Bool { true }

    func startAgain() {
        dots.forEach { view.scene.removeAnchor($0) }
        dots = []
        corners = []
        if let anchor { view.scene.removeAnchor(anchor) }
        anchor = nil
        plane = nil
        turn = 0
        message = String(localized: "Tap corner 1 of the paper, clockwise from top left")
    }

    private func table(at point: CGPoint) -> SIMD3<Float>? {
        let hit =
            view.raycast(from: point, allowing: .existingPlaneGeometry, alignment: .horizontal).first
            ?? view.raycast(from: point, allowing: .estimatedPlane, alignment: .horizontal).first
        return hit.map {
            let c = $0.worldTransform.columns.3
            return SIMD3(c.x, c.y, c.z)
        }
    }

    @objc private func tap(_ gesture: UITapGestureRecognizer) {
        guard !locked, anchor == nil else { return }
        guard let point = table(at: gesture.location(in: view)) else {
            message = String(localized: "No table there yet. Move the iPad slowly over it.")
            return
        }
        corners.append(point)
        let dot = AnchorEntity(world: point)
        dot.addChild(
            ModelEntity(
                mesh: .generateSphere(radius: 0.004), materials: [UnlitMaterial(color: .systemYellow)]))
        view.scene.addAnchor(dot)
        dots.append(dot)
        if corners.count < 4 {
            message = String(localized: "Tap corner \(corners.count + 1) of the paper")
        } else {
            fit()
        }
    }

    /// Centres the picture on the four corners, as large as fits inside them.
    private func fit() {
        let centre = corners.reduce(SIMD3<Float>(), +) / 4
        func length(_ a: Int, _ b: Int) -> Float { simd_distance(corners[a], corners[b]) }
        let across = (length(0, 1) + length(3, 2)) / 2
        let down = (length(1, 2) + length(0, 3)) / 2
        width = min(max(min(across, down / aspect), 0.03), 3)
        // The top edge gives the direction of the picture's x axis.
        let x = corners[1] - corners[0] + corners[2] - corners[3]
        turn = atan2(-x.z, x.x)
        dots.forEach { view.scene.removeAnchor($0) }
        dots = []
        corners = []

        let anchor = AnchorEntity(world: centre)
        let plane = ModelEntity(mesh: .generatePlane(width: 1, depth: aspect))
        anchor.addChild(plane)
        view.scene.addAnchor(anchor)
        self.anchor = anchor
        self.plane = plane
        paint()
        place()
        message = String(localized: "Drag, pinch or twist to adjust, then lock")
    }

    private func paint() {
        guard let plane, let texture else { return }
        var material = UnlitMaterial()
        material.color = .init(tint: .white, texture: .init(texture))
        material.blending = .transparent(opacity: .init(floatLiteral: Float(opacity)))
        plane.model?.materials = [material]
    }

    private func place() {
        plane?.scale = SIMD3(width, 1, width)
        plane?.orientation = simd_quatf(angle: turn, axis: SIMD3(0, 1, 0))
    }

    @objc private func pan(_ gesture: UIPanGestureRecognizer) {
        guard !locked, let anchor, gesture.numberOfTouches == 1,
            let point = table(at: gesture.location(in: view))
        else { return }
        anchor.setPosition(point, relativeTo: nil)
    }

    @objc private func pinch(_ gesture: UIPinchGestureRecognizer) {
        guard !locked, anchor != nil else { return }
        width = min(max(width * Float(gesture.scale), 0.03), 3)
        gesture.scale = 1
        place()
    }

    @objc private func rotate(_ gesture: UIRotationGestureRecognizer) {
        guard !locked, anchor != nil else { return }
        turn -= Float(gesture.rotation)
        gesture.rotation = 0
        place()
    }
}

private struct ARContainer: UIViewRepresentable {
    let view: ARView

    func makeUIView(context: Context) -> ARView { view }
    func updateUIView(_ view: ARView, context: Context) {}
}

struct AnchoredTrace: View {
    let picture: UIImage
    @Environment(\.dismiss) private var dismiss
    @StateObject private var anchoring = Anchoring()

    var body: some View {
        ZStack(alignment: .bottom) {
            ARContainer(view: anchoring.view).ignoresSafeArea()
            VStack {
                Text(anchoring.message)
                LabeledContent("Opacity") { Slider(value: $anchoring.opacity, in: 0.05...0.95) }
                HStack {
                    Button("Close") { dismiss() }
                    Spacer()
                    Toggle("Lock", isOn: $anchoring.locked).toggleStyle(.button)
                    Spacer()
                    Button("Start again") { anchoring.startAgain() }
                }
            }
            .padding()
            .frame(maxWidth: 420)
            .background(.regularMaterial, in: RoundedRectangle(cornerRadius: 12))
            .padding()
        }
        .onAppear {
            UIApplication.shared.isIdleTimerDisabled = true
            anchoring.start(picture)
        }
        .onDisappear { anchoring.stop() }
    }
}
#endif
