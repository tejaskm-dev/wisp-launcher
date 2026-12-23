import SwiftUI

/// Before a computer is linked, there's one thing to do.
struct Welcome: View {
    @State private var lit = false
    var body: some View {
        ZStack(alignment: .bottom) {
            Scene(lit: lit)
            Petals()
            LinearGradient(stops: [.init(color: .ink.opacity(0), location: 0.3), .init(color: .ink.opacity(0.85), location: 0.58), .init(color: .ink, location: 0.72)], startPoint: .top, endPoint: .bottom)
            VStack(alignment: .leading, spacing: 0) {
                Pic("wordmark").frame(height: 72)
                Text("Your servers and friends, wherever you are.").font(.fig(18)).foregroundStyle(Color.cream).padding(.top, 14)
                Text("On your computer, open Wisp, go to Settings, then Phone, and press Link a phone.").font(.fig(15.5)).foregroundStyle(Color.soft).padding(.top, 6)
                Button("Scan the code") { Wisp.shared.linking = true }.buttonStyle(.shrine(.paper, wide: true))
                    .background(alignment: .topTrailing) { Mascot(awake: true).frame(width: 96).alignmentGuide(.top) { $0[.bottom] - 3 }.padding(.trailing, 18) }
                    .padding(.top, 88)
            }
            .padding(.horizontal, 22)
            .padding(.bottom, 52)
        }
        .task {
            try? await Task.sleep(for: .seconds(0.7))
            lit = true
        }
    }
}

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
