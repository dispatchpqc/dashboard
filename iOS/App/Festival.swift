import SwiftUI

private struct HolidayDay: EnvironmentKey {
    static let defaultValue = Festival.today
}
extension EnvironmentValues {
    var holidayDay: Int {
        get { self[HolidayDay.self] }
        set { self[HolidayDay.self] = newValue }
    }
}
struct Festival: Decodable {
    let start, end, deep, ink, light: Int
    let title, key, stamp: String
    // Resources are bundled as loose PNG files, not an asset catalog.
    private static let artwork = NSCache<NSString, UIImage>()
    var picture: UIImage? {
        if let cached = Self.artwork.object(forKey: key as NSString) { return cached }
        guard let url = Bundle.main.url(forResource:key,withExtension:"png"),
              let bytes = try? Data(contentsOf:url),
              let image = UIImage(data:bytes,scale:3) else { return nil }
        Self.artwork.setObject(image, forKey:key as NSString)
        return image
    }
    static var today: Int { Int((Date().timeIntervalSince1970 + 25200) / 86400) }
    static let calendar: [Festival] = {
        guard let url = Bundle.main.url(forResource:"seasons",withExtension:"json"),
              let data = try? Data(contentsOf:url) else { return [] }
        return (try? JSONDecoder().decode([Festival].self,from:data)) ?? []
    }()
    static func active(_ day: Int) -> Festival? {
        calendar.first { $0.start <= day && day <= $0.end }
    }
    func rgb(_ n: Int) -> UIColor {
        UIColor(red:CGFloat(n >> 16)/255,green:CGFloat((n >> 8) & 255)/255,blue:CGFloat(n & 255)/255,alpha:1)
    }
    var base: Color { Color(uiColor:rgb(deep)) }
    var tint: Color {
        Color(uiColor:UIColor { traits in self.rgb(traits.userInterfaceStyle == .dark ? ink : light) })
    }
}
struct FestivalBanner: View {
    let event: Festival
    let day: Int
    @Environment(\.accessibilityReduceMotion) private var reduced
    @State private var floatUp = false
    var body: some View {
        HStack(spacing:0) {
            VStack(alignment:.leading,spacing:5) {
                Text(day == event.end ? "HÔM NAY  ·  \(event.stamp)" : "\(event.stamp)  ·  CÒN \(event.end-day) NGÀY")
                    .font(.caption2.bold()).tracking(1).foregroundStyle(Color(uiColor:event.rgb(event.ink)))
                Text(event.title).font(.headline.bold()).foregroundStyle(.white).fixedSize(horizontal:false,vertical:true)
            }.padding(.leading,16).padding(.vertical,12)
            Spacer(minLength:0)
            Group {
                if let picture = event.picture {
                    Image(uiImage:picture).resizable().scaledToFit()
                } else {
                    Image(systemName:"sparkles").font(.largeTitle).foregroundStyle(Color(uiColor:event.rgb(event.ink)))
                }
            }.frame(width:104,height:76)
                .offset(y: reduced ? 0 : (floatUp ? -3 : 3))
                .animation(reduced ? nil : .easeInOut(duration:2.8).repeatForever(autoreverses:true),value:floatUp)
                .accessibilityHidden(true)
        }.background(LinearGradient(colors:[event.base,Color(uiColor:event.rgb(event.deep).withAlphaComponent(0.88))],startPoint:.leading,endPoint:.trailing),in:RoundedRectangle(cornerRadius:20))
        .onAppear { floatUp = true }
    }
}

