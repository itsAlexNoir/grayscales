import SwiftUI
import UIKit

struct CameraPicker: UIViewControllerRepresentable {
    let take: (UIImage) -> Void
    @Environment(\.dismiss) private var dismiss

    func makeUIViewController(context: Context) -> UIImagePickerController {
        let picker = UIImagePickerController()
        picker.sourceType = .camera
        picker.delegate = context.coordinator
        return picker
    }

    func updateUIViewController(_ picker: UIImagePickerController, context: Context) {}

    func makeCoordinator() -> Coordinator { Coordinator(self) }

    final class Coordinator: NSObject, UIImagePickerControllerDelegate,
        UINavigationControllerDelegate
    {
        private let parent: CameraPicker

        init(_ parent: CameraPicker) { self.parent = parent }

        func imagePickerController(
            _ picker: UIImagePickerController,
            didFinishPickingMediaWithInfo info: [UIImagePickerController.InfoKey: Any]
        ) {
            if let image = info[.originalImage] as? UIImage { parent.take(image) }
            parent.dismiss()
        }

        func imagePickerControllerDidCancel(_ picker: UIImagePickerController) {
            parent.dismiss()
        }
    }
}

/// A file to hand to the system's share sheet, which also prints and saves.
struct Shared: Identifiable {
    let id = UUID()
    let url: URL
}

struct ShareSheet: UIViewControllerRepresentable {
    let url: URL

    func makeUIViewController(context: Context) -> UIActivityViewController {
        UIActivityViewController(activityItems: [url], applicationActivities: nil)
    }

    func updateUIViewController(_ controller: UIActivityViewController, context: Context) {}
}

/// Paper sizes in points, 1/72 inch.
enum Paper: String, CaseIterable {
    case a4 = "A4", a3 = "A3", letter = "Letter"

    private var size: CGSize {
        switch self {
        case .a4: CGSize(width: 595.28, height: 841.89)
        case .a3: CGSize(width: 841.89, height: 1190.55)
        case .letter: CGSize(width: 612, height: 792)
        }
    }

    /// One page with the picture as large as the margins allow, and the printed
    /// size of a grid cell written under it.
    func pdf(of image: UIImage, cell: CGSize?) -> URL? {
        let landscape = image.size.width > image.size.height
        let page = landscape ? CGSize(width: size.height, height: size.width) : size
        let margin: CGFloat = 28
        let footer: CGFloat = 18
        let k = min(
            (page.width - 2 * margin) / image.size.width,
            (page.height - 2 * margin - footer) / image.size.height)
        let drawn = CGSize(width: image.size.width * k, height: image.size.height * k)
        let origin = CGPoint(
            x: (page.width - drawn.width) / 2, y: (page.height - footer - drawn.height) / 2)
        let url = FileManager.default.temporaryDirectory.appending(path: "study-\(rawValue).pdf")
        let renderer = UIGraphicsPDFRenderer(bounds: CGRect(origin: .zero, size: page))
        do {
            try renderer.writePDF(to: url) { context in
                context.beginPage()
                image.draw(in: CGRect(origin: origin, size: drawn))
                var note = "\(rawValue), print at 100%"
                if let cell {
                    let cm = { (pixels: CGFloat) in pixels * k / 72 * 2.54 }
                    note += String(
                        format: " · grid cell %.1f × %.1f cm", cm(cell.width), cm(cell.height))
                }
                (note as NSString).draw(
                    at: CGPoint(x: margin, y: page.height - margin - 6),
                    withAttributes: [.font: UIFont.systemFont(ofSize: 9)])
            }
        } catch {
            return nil
        }
        return url
    }
}

func png(of image: UIImage) -> URL? {
    let url = FileManager.default.temporaryDirectory.appending(path: "study.png")
    guard let data = image.pngData(), (try? data.write(to: url)) != nil else { return nil }
    return url
}
