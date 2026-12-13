import SwiftUI

/// One step of painting the reference.
struct PlanStep {
    /// What to paint now, and the sheet once it is painted.
    let now, after: UIImage
    /// The gray the step lays down, 0 black to 1 white.
    let tone: Double
}

/// The order to paint the reference in, one value at a time.
struct PlanView: View {
    @ObservedObject var model: Model
    @Environment(\.dismiss) private var dismiss
    @State private var steps: [PlanStep] = []
    @State private var index = 0
    @State private var showingResult = false
    @State private var shared: Shared?

    var body: some View {
        NavigationStack {
            VStack(spacing: 12) {
                Picker(
                    "Medium",
                    selection: Binding(
                        get: { model.project.medium }, set: { model.project.choose($0) })
                ) {
                    ForEach(Medium.all.indices, id: \.self) { Text(Medium.all[$0].name) }
                }
                .pickerStyle(.menu)
                Picker("Order", selection: $model.project.darkFirst) {
                    Text("Light to dark").tag(false)
                    Text("Dark to light").tag(true)
                }
                .pickerStyle(.segmented)
                .frame(maxWidth: 420)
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
        .onAppear(perform: load)
        .onChange(of: model.project.darkFirst) { load() }
        .onChange(of: model.project.medium) { load() }
    }

    private func load() {
        let dark = model.project.darkFirst
        model.canvas?.use(model.settings)
        steps = []
        while let next = model.canvas?.planStep(steps.count, darkFirst: dark) { steps.append(next) }
        // Carry on from the first step not yet ticked off.
        index = steps.indices.first { !ticked($0) } ?? 0
        showingResult = false
    }

    private func bit(_ step: Int) -> Int { 1 << (step + (model.project.darkFirst ? 16 : 0)) }

    private func ticked(_ step: Int) -> Bool { model.project.stepsDone & bit(step) != 0 }

    private func move(_ by: Int) {
        index = min(max(index + by, 0), steps.count - 1)
        showingResult = false
    }

    private func label(_ step: Int) -> String {
        String(localized: "Step \(step + 1) of \(steps.count)")
    }

    @ViewBuilder private func step(_ shown: PlanStep) -> some View {
        HStack(spacing: 24) {
            Button("Previous step", systemImage: "chevron.left") { move(-1) }
                .disabled(index == 0)
            Text(label(index)).font(.headline).monospacedDigit()
            Button("Next step", systemImage: "chevron.right") { move(1) }
                .disabled(index == steps.count - 1)
        }
        .labelStyle(.iconOnly)
        Image(uiImage: showingResult ? shown.after : shown.now)
            .resizable().scaledToFit()
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .contentShape(Rectangle())
            .gesture(
                DragGesture(minimumDistance: 30).onEnded { drag in
                    if abs(drag.translation.width) > abs(drag.translation.height) {
                        move(drag.translation.width < 0 ? 1 : -1)
                    }
                })
        Picker("Show", selection: $showingResult) {
            Text("Paint now").tag(false)
            Text("After this step").tag(true)
        }
        .pickerStyle(.segmented)
        .frame(maxWidth: 420)
        HStack(spacing: 8) {
            RoundedRectangle(cornerRadius: 4).fill(Color(white: shown.tone))
                .stroke(.secondary)
                .frame(width: 28, height: 28)
                .accessibilityHidden(true)
            Text("Paint the orange areas with this value.")
        }
        if model.project.medium > 0 {
            Text(Medium.all[model.project.medium].tip)
                .font(.footnote).multilineTextAlignment(.center)
        }
        if !model.project.darkFirst {
            Text("Leave the blue stripes: that is your white paper.")
                .font(.footnote).foregroundStyle(.secondary)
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
        let size = CGSize(
            width: width * 2 + margin * 3,
            height: Double((steps.count + 1) / 2) * (height + caption + margin) + margin)
        let format = UIGraphicsImageRendererFormat()
        format.scale = 1
        format.opaque = true
        return UIGraphicsImageRenderer(size: size, format: format).image { context in
            UIColor.white.setFill()
            context.fill(CGRect(origin: .zero, size: size))
            for (i, step) in steps.enumerated() {
                let x = margin + Double(i % 2) * (width + margin)
                let y = margin + Double(i / 2) * (height + caption + margin)
                (label(i) as NSString).draw(
                    at: CGPoint(x: x, y: y),
                    withAttributes: [
                        .font: UIFont.boldSystemFont(ofSize: 24), .foregroundColor: UIColor.black,
                    ])
                UIColor(white: step.tone, alpha: 1).setFill()
                let swatch = CGRect(x: x + width - 56, y: y, width: 56, height: 28)
                context.fill(swatch)
                UIColor.black.setStroke()
                context.stroke(swatch)
                step.now.draw(in: CGRect(x: x, y: y + caption, width: width, height: height))
            }
        }
    }
}
