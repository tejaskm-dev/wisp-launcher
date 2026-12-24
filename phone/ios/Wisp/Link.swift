import SwiftUI


/// The straw-hat ghost: breathes, blinks, and sleeps when the server does.
struct Mascot: View {
    let awake: Bool
    @State private var shut = false
    @State private var breath = false
    @Environment(\.calm) private var calm
    var body: some View {
        ZStack {
            Pic("ghost").overlay {
                GeometryReader { space in
                    let size = space.size
                    Image(uiImage: Art.image(shut ? "shutL" : "eyeL")).resizable().scaledToFit().frame(width: size.width * (shut ? 0.088 : 0.056), height: size.height * (shut ? 0.09 : 0.176)).position(x: size.width * 0.608, y: size.height * 0.412)
                    Image(uiImage: Art.image(shut ? "shutR" : "eyeR")).resizable().scaledToFit().frame(width: size.width * (shut ? 0.088 : 0.058), height: size.height * (shut ? 0.09 : 0.176)).position(x: size.width * 0.776, y: size.height * 0.399)
                }
            }
            .opacity(awake ? 1 : 0)
            Pic("g-sleep").scaleEffect(1.15, anchor: .bottom).opacity(awake ? 0 : 0.85)
        }
        .scaleEffect(x: breath ? 1.015 : 1, y: breath ? 0.985 : 1, anchor: .bottom)
        .animation(.easeInOut(duration: 0.5), value: awake)
        .onAppear { if !calm { withAnimation(.easeInOut(duration: 1.8).repeatForever(autoreverses: true)) { breath = true } } }
        .task {
            while !Task.isCancelled {
                try? await Task.sleep(for: .seconds(.random(in: 2.4...5.6)))
                shut = true
                try? await Task.sleep(for: .seconds(0.13))
                shut = false
            }
        }
        .accessibilityHidden(true)
    }
}
