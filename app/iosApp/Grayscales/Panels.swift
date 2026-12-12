import SwiftUI

/// The value scale under the toolbar: tap a value to single it out.
struct ValueStrip: View {
    @ObservedObject var model: Model

    var body: some View {
        let cuts = model.info.cuts
        HStack(spacing: 2) {
            ForEach(Array(model.info.colours.enumerated()), id: \.offset) { group, colour in
                let low = group == 0 ? 0 : cuts[group - 1]
                let high = group < cuts.count ? cuts[group] : 255
                Button { model.select(group) } label: {
                    VStack(spacing: 2) {
                        RoundedRectangle(cornerRadius: 4).fill(colour)
                            .frame(height: 22)
                            .overlay(
                                RoundedRectangle(cornerRadius: 4).stroke(
                                    model.selected == group ? Color.accentColor : .gray,
                                    lineWidth: model.selected == group ? 3 : 0.5))
                        Text("\(group + 1) · \(low * 100 / 255)–\(high * 100 / 255)%")
                            .font(.caption2).foregroundStyle(.secondary)
                            .lineLimit(1).minimumScaleFactor(0.5)
                    }
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Value \(group + 1)")
            }
        }
        .padding(.horizontal)
        .padding(.bottom, 4)
    }
}

struct ValuesPanel: View {
    @ObservedObject var model: Model

    var body: some View {
        Form {
            Section("Groups") {
                Stepper("\(model.groups) values", value: $model.groups, in: 2...12)
                LabeledContent("Simplify") { Slider(value: $model.sigma, in: 0...45) }
                Toggle("Fit to the picture", isOn: $model.fitted)
                Toggle("Perceived lightness (L*)", isOn: $model.lightness)
            }
            Section("Scale") {
                Histogram(counts: model.info.histogram, cuts: model.info.cuts).frame(height: 70)
                ForEach(model.info.cuts.indices, id: \.self) { i in
                    LabeledContent("\(i + 1)|\(i + 2): \(model.info.cuts[i] * 100 / 255)%") {
                        Slider(
                            value: Binding(
                                get: {
                                    i < model.info.cuts.count ? Double(model.info.cuts[i]) : 0
                                },
                                set: { model.canvas?.setCut(i, Int($0)) }),
                            in: 1...255)
                    }
                }
                Button("Reset scale") { model.canvas?.resetCuts() }
            }
            Section("Selected value") {
                Picker("Show it by", selection: $model.selectMode) {
                    Text("Colour").tag(Model.SelectMode.highlight)
                    Text("Blinking").tag(Model.SelectMode.blink)
                    Text("Hiding the rest").tag(Model.SelectMode.isolate)
                }
                ColorPicker(
                    "Selection colour", selection: $model.selectionColour, supportsOpacity: false)
            }
            Section("Appearance") {
                Picker("Palette", selection: $model.palette) {
                    Text("Grays").tag(UInt32(0))
                    Text("Sepia").tag(UInt32(1))
                    Text("Cool").tag(UInt32(2))
                    Text("Hues").tag(UInt32(3))
                }
                Picker("Outlines", selection: $model.outline) {
                    Text("Off").tag(UInt32(0))
                    Text("Over values").tag(UInt32(1))
                    Text("Lines only").tag(UInt32(2))
                    Text("Inverted lines").tag(UInt32(3))
                }
                if model.outline != 0 {
                    LabeledContent("Line width") {
                        Slider(value: $model.outlineWidth, in: 1...8)
                    }
                }
            }
        }
        .frame(minWidth: 380, minHeight: 640)
    }
}

/// How much of the picture has each value, with the borders of the groups.
private struct Histogram: View {
    let counts: [Int]
    let cuts: [Int]

    var body: some View {
        SwiftUI.Canvas { context, size in
            let top = CGFloat(max(counts.max() ?? 1, 1))
            let step = size.width / 256
            for (value, count) in counts.enumerated() {
                let h = size.height * CGFloat(count) / top
                context.fill(
                    Path(
                        CGRect(
                            x: CGFloat(value) * step, y: size.height - h, width: step, height: h)),
                    with: .color(.gray))
            }
            for cut in cuts {
                context.fill(
                    Path(CGRect(x: CGFloat(cut) * step, y: 0, width: 1.5, height: size.height)),
                    with: .color(.accentColor))
            }
        }
    }
}

struct AdjustPanel: View {
    @ObservedObject var model: Model

    var body: some View {
        Form {
            LabeledContent("Brightness") { Slider(value: $model.brightness, in: -0.5...0.5) }
            LabeledContent("Contrast") { Slider(value: $model.contrast, in: 0.5...2) }
            LabeledContent("Saturation") { Slider(value: $model.saturation, in: 0...2) }
            Button("Reset") {
                model.brightness = 0
                model.contrast = 1
                model.saturation = 1
            }
        }
        .frame(minWidth: 340, minHeight: 280)
    }
}

/// What the eyedropper is over.
struct PickCard: View {
    let pick: Model.Pick

    var body: some View {
        let colour = UIColor(
            red: Double(pick.r) / 255, green: Double(pick.g) / 255, blue: Double(pick.b) / 255,
            alpha: 1)
        var h: CGFloat = 0, s: CGFloat = 0, b: CGFloat = 0, a: CGFloat = 0
        colour.getHue(&h, saturation: &s, brightness: &b, alpha: &a)
        return HStack(spacing: 12) {
            RoundedRectangle(cornerRadius: 6).fill(Color(colour)).frame(width: 44, height: 44)
            VStack(alignment: .leading) {
                Text("Value \(pick.value)% · group \(pick.group + 1)").bold()
                Text(String(format: "#%02X%02X%02X  RGB %d %d %d", pick.r, pick.g, pick.b,
                            pick.r, pick.g, pick.b))
                Text("HSB \(Int(h * 360))° \(Int(s * 100))% \(Int(b * 100))%")
            }
            .font(.callout.monospacedDigit())
        }
        .padding(10)
        .background(.regularMaterial, in: RoundedRectangle(cornerRadius: 10))
    }
}
