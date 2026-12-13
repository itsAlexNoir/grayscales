import PhotosUI
import SwiftUI
import UniformTypeIdentifiers

/// A painting compared with its reference.
struct Checked {
    let straightened, reference, work, difference: UIImage
    /// The share of the picture that is too light and too dark, 0 to 1.
    let tooLight, tooDark: Double
}

/// Photograph the painting, mark its corners, and see where its values differ.
struct CheckView: View {
    @ObservedObject var model: Model
    @Environment(\.dismiss) private var dismiss
    @State private var photo: (image: UIImage, data: Photo)?
    /// The corners of the paper, as shares of the photo, clockwise from top left.
    @State private var corners = Self.start
    @State private var checked: Checked?
    @State private var shown = Shown.difference
    @State private var picked: PhotosPickerItem?
    @State private var picking = false
    @State private var choosingFile = false
    @State private var taking = false

    private enum Shown: Hashable { case difference, values, painting }

    private static let start = [
        CGPoint(x: 0.1, y: 0.1), CGPoint(x: 0.9, y: 0.1),
        CGPoint(x: 0.9, y: 0.9), CGPoint(x: 0.1, y: 0.9),
    ]

    var body: some View {
        NavigationStack {
            Group {
                if let checked {
                    result(checked)
                } else if let photo {
                    marking(photo.image)
                } else {
                    choosing
                }
            }
            .padding()
            .navigationTitle("Check my work")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Done") {
                        keep()
                        dismiss()
                    }
                }
            }
        }
        .photosPicker(isPresented: $picking, selection: $picked, matching: .images)
        .onChange(of: picked) {
            guard let item = picked else { return }
            picked = nil
            Task { if let data = try? await item.loadTransferable(type: Data.self) { use(data) } }
        }
        .fileImporter(isPresented: $choosingFile, allowedContentTypes: [.image]) { result in
            guard let url = try? result.get() else { return }
            let scoped = url.startAccessingSecurityScopedResource()
            defer { if scoped { url.stopAccessingSecurityScopedResource() } }
            if let data = try? Data(contentsOf: url) { use(data) }
        }
        .fullScreenCover(isPresented: $taking) {
            CameraPicker { image in
                if let data = image.jpegData(compressionQuality: 0.95) { use(data) }
            }
            .ignoresSafeArea()
        }
        .dropDestination(for: Data.self) { items, _ in
            guard let data = items.first else { return false }
            use(data)
            return true
        }
    }

    private var choosing: some View {
        VStack(spacing: 14) {
            Text("Photograph your painting, or choose a photo of it.")
                .multilineTextAlignment(.center)
            #if !targetEnvironment(macCatalyst)
            if UIImagePickerController.isSourceTypeAvailable(.camera) {
                Button("Take a photo", systemImage: "camera") { taking = true }
                    .buttonStyle(.borderedProminent)
            }
            #endif
            Button("Photos", systemImage: "photo") { picking = true }
                .buttonStyle(.bordered)
            Button("Files", systemImage: "folder") { choosingFile = true }
                .buttonStyle(.bordered)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
    }

    private func use(_ data: Data) {
        guard let read = Photo(data: data),
            let image = Library.image(read.rgba, width: read.width, height: read.height)
        else {
            model.notice = String(localized: "The photo could not be read")
            return
        }
        keep()
        photo = (image, read)
        corners = Self.start
    }

    private func marking(_ image: UIImage) -> some View {
        VStack(spacing: 12) {
            Text("Drag the four points to the corners of your paper.")
            GeometryReader { space in
                let scale = min(
                    space.size.width / image.size.width, space.size.height / image.size.height)
                let size = CGSize(width: image.size.width * scale, height: image.size.height * scale)
                ZStack {
                    Image(uiImage: image).resizable().accessibilityHidden(true)
                    Path { path in
                        path.addLines(
                            corners.map { CGPoint(x: $0.x * size.width, y: $0.y * size.height) })
                        path.closeSubpath()
                    }
                    .stroke(.yellow, lineWidth: 2)
                    ForEach(corners.indices, id: \.self) { i in
                        Circle()
                            .strokeBorder(.yellow, lineWidth: 3)
                            .background(Circle().fill(.black.opacity(0.2)))
                            .frame(width: 30, height: 30)
                            .frame(width: 48, height: 48)
                            .contentShape(Rectangle())
                            .position(x: corners[i].x * size.width, y: corners[i].y * size.height)
                            .gesture(
                                DragGesture(coordinateSpace: .named("paper")).onChanged { drag in
                                    corners[i] = CGPoint(
                                        x: min(max(drag.location.x / size.width, 0), 1),
                                        y: min(max(drag.location.y / size.height, 0), 1))
                                }
                            )
                            .accessibilityLabel("Corner \(i + 1)")
                    }
                }
                .frame(width: size.width, height: size.height)
                .coordinateSpace(name: "paper")
                .frame(width: space.size.width, height: space.size.height)
            }
            HStack {
                Button("Another photo") { photo = nil }
                Button("Compare", action: compare).buttonStyle(.borderedProminent)
            }
        }
    }

    private func compare() {
        guard let photo else { return }
        let points = corners.map {
            CGPoint(
                x: $0.x * CGFloat(photo.data.width), y: $0.y * CGFloat(photo.data.height))
        }
        checked = model.canvas?.check(photo.data, corners: points)
    }

    private func result(_ checked: Checked) -> some View {
        VStack(spacing: 10) {
            Picker("Show", selection: $shown) {
                Text("Differences").tag(Shown.difference)
                Text("Values").tag(Shown.values)
                Text("My painting").tag(Shown.painting)
            }
            .pickerStyle(.segmented)
            .frame(maxWidth: 420)
            Group {
                switch shown {
                case .difference: picture(checked.difference)
                case .values: Divided(left: checked.reference, right: checked.work)
                case .painting: picture(checked.straightened)
                }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            if shown == .values {
                Text("Reference on the left, your painting on the right.")
            } else {
                HStack(spacing: 20) {
                    legend(
                        Color(red: 36 / 255, green: 104 / 255, blue: 214 / 255),
                        "Too light: \(Int((checked.tooLight * 100).rounded()))%")
                    legend(
                        Color(red: 224 / 255, green: 112 / 255, blue: 24 / 255),
                        "Too dark: \(Int((checked.tooDark * 100).rounded()))%")
                }
            }
            Text(
                "Room light changes a photo, so the lightest and darkest points were matched before comparing."
            )
            .font(.footnote).foregroundStyle(.secondary).multilineTextAlignment(.center)
            HStack {
                Button("Adjust corners") { self.checked = nil }
                Button("Another photo") {
                    keep()
                    photo = nil
                }
            }
        }
    }

    private func picture(_ image: UIImage) -> some View {
        Image(uiImage: image).resizable().scaledToFit()
    }

    private func legend(_ colour: Color, _ text: LocalizedStringKey) -> some View {
        HStack(spacing: 6) {
            RoundedRectangle(cornerRadius: 3).fill(colour).frame(width: 14, height: 14)
                .accessibilityHidden(true)
            Text(text)
        }
    }

    /// Each painting checked joins the project's progress photos, once.
    private func keep() {
        if let checked, let id = model.study?.id,
            let data = checked.straightened.jpegData(compressionQuality: 0.9)
        {
            Library.addToTimeline(data, for: id)
        }
        checked = nil
    }
}

/// Two pictures of one size, one each side of a divider to drag.
private struct Divided: View {
    let left, right: UIImage
    @State private var split = 0.5

    var body: some View {
        Image(uiImage: left).resizable().scaledToFit()
            .overlay {
                GeometryReader { space in
                    let x = space.size.width * split
                    ZStack(alignment: .leading) {
                        Image(uiImage: right).resizable()
                            .mask(alignment: .trailing) {
                                Rectangle().frame(width: max(0, space.size.width - x))
                            }
                        Color.clear.frame(width: 44)
                            .overlay { Color.yellow.frame(width: 2) }
                            .contentShape(Rectangle())
                            .offset(x: x - 22)
                            .accessibilityElement()
                            .accessibilityLabel("Divider between reference and painting")
                            .accessibilityValue("\(Int(split * 100))%")
                            .accessibilityAdjustableAction { direction in
                                split = min(
                                    max(split + (direction == .increment ? 0.1 : -0.1), 0), 1)
                            }
                    }
                    .contentShape(Rectangle())
                    .gesture(
                        DragGesture(minimumDistance: 0).onChanged {
                            split = min(max($0.location.x / space.size.width, 0), 1)
                        })
                }
            }
    }
}
