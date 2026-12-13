import SwiftUI

/// One step of painting the reference.
struct PlanStep {
    /// What to paint now, and the sheet once it is painted.
    let now, after: UIImage
    /// The gray the step lays down, 0 black to 1 white.
    let tone: Double
    /// Laid with white chalk, on toned paper.
    let chalk: Bool
}

/// The order to paint the reference in, one value at a time.
struct PlanView: View {
    @ObservedObject var model: Model
    @Environment(\.dismiss) private var dismiss
    @State private var steps: [PlanStep] = []
    @State private var index = 0
    @State private var shown = Shown.now
    @State private var whites: (image: UIImage, highlights: Int)?
    @State private var photographing = false
    @State private var shared: Shared?

    private enum Shown: Hashable { case now, after, whites }

    /// Common papers, by tone in percent of white.
    private static let papers = [
        (0, String(localized: "White paper")), (85, String(localized: "Cream paper")),
        (55, String(localized: "Grey paper")), (30, String(localized: "Dark paper")),
        (8, String(localized: "Black paper")),
    ]

    private var toned: Bool { model.project.paper > 0 }

    private func use(paper: Int) {
        guard paper != model.project.paper else { return }
        model.project.paper = paper
        model.project.stepsDone = 0
    }

    var body: some View {
        NavigationStack {
            VStack(spacing: 12) {
                HStack {
                    Picker(
                        "Medium",
                        selection: Binding(
                            get: { model.project.medium }, set: { model.project.choose($0) })
                    ) {
                        ForEach(Medium.all.indices, id: \.self) { Text(Medium.all[$0].name) }
                    }
                    .pickerStyle(.menu)
                    Menu {
                        ForEach(Self.papers, id: \.0) { paper in
                            Button(paper.1) { use(paper: paper.0) }
                        }
                        Button("Photograph the sheet…") { photographing = true }
                    } label: {
                        Label(
                            Self.papers.first { $0.0 == model.project.paper }?.1
                                ?? String(localized: "Paper \(model.project.paper)% of white"),
                            systemImage: "doc")
                    }
                }
                if toned {
                    Slider(
                        value: Binding(
                            get: { Double(model.project.paper) },
                            set: { use(paper: Int($0.rounded())) }),
                        in: 1...99
                    ) { Text("Paper tone") }
                    .frame(maxWidth: 420)
                    Text("Darks in charcoal or pencil, lights in white chalk, the rest bare.")
                        .font(.footnote).multilineTextAlignment(.center)
                } else {
                    Picker("Order", selection: $model.project.darkFirst) {
                        Text("Light to dark").tag(false)
                        Text("Dark to light").tag(true)
                    }
                    .pickerStyle(.segmented)
                    .frame(maxWidth: 420)
                }
                if steps.indices.contains(index) {
                    step(steps[index])
                } else {
                    Text("The reference is a single flat value, so there is nothing to plan.")
                        .multilineTextAlignment(.center)
                        .frame(maxWidth: .infinity, maxHeight: .infinity)
                }
            }
            .padding()
            .navigationTitle("Step plan")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Done") { dismiss() }
                }
                ToolbarItem(placement: .primaryAction) {
                    Button("All steps on one sheet", systemImage: "square.and.arrow.up") {
                        if let url = png(of: sheet()) { shared = Shared(url: url) }
                    }
                    .disabled(steps.isEmpty)
                }
            }
        }
        .sharing($shared)
        .sheet(isPresented: $photographing) {
            NavigationStack {
                VStack(spacing: 16) {
                    Text(
                        "Put the sheet in the middle of the photo, with some white paper beside it."
                    )
                    .multilineTextAlignment(.center)
                    PhotoButtons { photo in
                        let tone = Int(
                            gs_paper_tone(photo.rgba, UInt32(photo.width), UInt32(photo.height)))
                        // As light as white paper is white paper.
                        use(paper: tone >= 95 ? 0 : tone)
                        photographing = false
                    }
                }
                .padding()
                .toolbar { Button("Cancel") { photographing = false } }
            }
        }
        .onAppear(perform: load)
        .onChange(of: model.project.darkFirst) { load() }
        .onChange(of: model.project.medium) { load() }
        .onChange(of: model.project.paper) { load() }
    }

    private func load() {
        let dark = model.project.darkFirst
        model.canvas?.use(model.settings)
        steps = []
        while let next = model.canvas?.planStep(
            steps.count, darkFirst: dark, paper: model.project.paper)
        {
            steps.append(next)
        }
        // Only washes leave the paper itself as the white.
        whites = toned || dark ? nil : model.canvas?.whites()
        // Carry on from the first step not yet ticked off.
        index = steps.indices.first { !ticked($0) } ?? 0
        shown = .now
    }

    private func bit(_ step: Int) -> Int {
        1 << (step + (model.project.darkFirst && !toned ? 16 : 0))
    }

    private func ticked(_ step: Int) -> Bool { model.project.stepsDone & bit(step) != 0 }

    private func move(_ by: Int) {
        index = min(max(index + by, 0), steps.count - 1)
        shown = .now
    }

    private func label(_ step: Int) -> String {
        String(localized: "Step \(step + 1) of \(steps.count)")
    }

    private func picture(_ step: PlanStep) -> UIImage {
        switch shown {
        case .now: step.now
        case .after: step.after
        case .whites: whites?.image ?? step.now
        }
    }

    @ViewBuilder private func step(_ current: PlanStep) -> some View {
        HStack(spacing: 24) {
            Button("Previous step", systemImage: "chevron.left") { move(-1) }
                .disabled(index == 0)
            Text(label(index)).font(.headline).monospacedDigit()
            Button("Next step", systemImage: "chevron.right") { move(1) }
                .disabled(index == steps.count - 1)
        }
        .labelStyle(.iconOnly)
        Image(uiImage: picture(current))
            .resizable().scaledToFit()
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .contentShape(Rectangle())
            .gesture(
                DragGesture(minimumDistance: 30).onEnded { drag in
                    if abs(drag.translation.width) > abs(drag.translation.height) {
                        move(drag.translation.width < 0 ? 1 : -1)
                    }
                })
        Picker("Show", selection: $shown) {
            Text("Paint now").tag(Shown.now)
            Text("After this step").tag(Shown.after)
            if whites != nil { Text("Whites").tag(Shown.whites) }
        }
        .pickerStyle(.segmented)
        .frame(maxWidth: 420)
        if shown == .whites, let whites {
            Text(
                "Keep the striped areas unpainted. Small highlights ringed in red: \(whites.highlights)."
            )
            .font(.footnote).multilineTextAlignment(.center)
        }
        if shown != .whites {
            HStack(spacing: 8) {
                RoundedRectangle(cornerRadius: 4).fill(Color(white: current.tone))
                    .stroke(.secondary)
                    .frame(width: 28, height: 28)
                    .accessibilityHidden(true)
                if current.chalk {
                    Text("Add white chalk to the orange areas until they reach this value.")
                } else {
                    Text("Paint the orange areas with this value.")
                }
            }
            if model.project.medium > 0 {
                Text(Medium.all[model.project.medium].tip)
                    .font(.footnote).multilineTextAlignment(.center)
            }
            if !model.project.darkFirst && !toned {
                Text("Leave the blue stripes: that is your white paper.")
                    .font(.footnote).foregroundStyle(.secondary)
            }
        }
        Toggle(
            "Step done", systemImage: ticked(index) ? "checkmark.circle.fill" : "circle",
            isOn: Binding(
                get: { ticked(index) },
                set: { done in
                    if done {
                        model.project.stepsDone |= bit(index)
                    } else {
                        model.project.stepsDone &= ~bit(index)
                    }
                })
        )
        .toggleStyle(.button)
    }

    /// Every step's areas to paint, two to a row, to print or keep by the easel.
    private func sheet() -> UIImage {
        guard let first = steps.first else { return UIImage() }
        let width = 600.0
        let height = width * first.now.size.height / first.now.size.width
        let (margin, caption) = (24.0, 36.0)
        // The white to keep comes first, when there is one.
        var panels = steps.indices.map { (label($0), steps[$0].now, Double?(steps[$0].tone)) }
        if let whites {
            panels.insert((String(localized: "Whites"), whites.image, nil), at: 0)
        }
        let size = CGSize(
            width: width * 2 + margin * 3,
            height: Double((panels.count + 1) / 2) * (height + caption + margin) + margin)
        let format = UIGraphicsImageRendererFormat()
        format.scale = 1
        format.opaque = true
        return UIGraphicsImageRenderer(size: size, format: format).image { context in
            UIColor.white.setFill()
            context.fill(CGRect(origin: .zero, size: size))
            for (i, panel) in panels.enumerated() {
                let x = margin + Double(i % 2) * (width + margin)
                let y = margin + Double(i / 2) * (height + caption + margin)
                (panel.0 as NSString).draw(
                    at: CGPoint(x: x, y: y),
                    withAttributes: [
                        .font: UIFont.boldSystemFont(ofSize: 24), .foregroundColor: UIColor.black,
                    ])
                if let tone = panel.2 {
                    UIColor(white: tone, alpha: 1).setFill()
                    let swatch = CGRect(x: x + width - 56, y: y, width: 56, height: 28)
                    context.fill(swatch)
                    UIColor.black.setStroke()
                    context.stroke(swatch)
                }
                panel.1.draw(in: CGRect(x: x, y: y + caption, width: width, height: height))
            }
        }
    }
}
