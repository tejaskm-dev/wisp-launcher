#if targetEnvironment(simulator)
import CoreImage.CIFilterBuiltins
import UIKit

/// The simulator has no camera. This is a desk with a computer showing a code on it: the one in the
/// app's `code` setting (`xcrun simctl spawn <device> defaults write app.wisp.phone code wisp://link/...`).
final class PretendCamera: UIView {
    var seen: (String?, [CGPoint]) -> Void = { _, _ in }
    private var timer: Timer?
    private let card = UIImageView()

    override init(frame: CGRect) {
        super.init(frame: frame)
        backgroundColor = UIColor(red: 0.2, green: 0.21, blue: 0.24, alpha: 1)
        card.layer.magnificationFilter = .nearest
        card.backgroundColor = .white
        addSubview(card)
        timer = Timer.scheduledTimer(withTimeInterval: 0.3, repeats: true) { [weak self] _ in self?.look() }
    }
    required init?(coder: NSCoder) { fatalError() }
    deinit { timer?.invalidate() }

    private func look() {
        guard let code = UserDefaults.standard.string(forKey: "code"), !code.isEmpty else { card.isHidden = true; return seen(nil, []) }
        if card.isHidden || card.image == nil {
            let maker = CIFilter.qrCodeGenerator()
            maker.message = Data(code.utf8)
            guard let made = maker.outputImage, let drawn = CIContext().createCGImage(made, from: made.extent) else { return }
            card.image = UIImage(cgImage: drawn)
            card.isHidden = false
        }
        card.transform = .identity
        card.frame = CGRect(x: bounds.midX - 62, y: bounds.midY - 96, width: 150, height: 150)
        card.transform = CGAffineTransform(rotationAngle: -0.12)
        let size = card.bounds.size, inset: CGFloat = 5
        seen(code, [CGPoint(x: inset, y: inset), CGPoint(x: size.width - inset, y: inset), CGPoint(x: size.width - inset, y: size.height - inset), CGPoint(x: inset, y: size.height - inset)].map { card.convert($0, to: self) })
    }
}
#endif
