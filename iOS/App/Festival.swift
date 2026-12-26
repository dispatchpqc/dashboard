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
        let key = "scene-" + self.key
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
        var left = 0, right = calendar.count
        while left < right {
            let mid = (left+right)/2
            if calendar[mid].end < day { left = mid+1 } else { right = mid }
        }
        return left < calendar.count && calendar[left].start <= day ? calendar[left] : nil
    }
    func rgb(_ n: Int) -> UIColor {
        UIColor(red:CGFloat(n >> 16)/255,green:CGFloat((n >> 8) & 255)/255,blue:CGFloat(n & 255)/255,alpha:1)
    }
    var base: Color { Color(uiColor:rgb(deep)) }
    var tint: Color {
        Color(uiColor:UIColor { traits in self.rgb(traits.userInterfaceStyle == .dark ? ink : light) })
    }
}
extension Festival {
    var highlight: Color { Color(uiColor:rgb(ink)) }
    func wash(_ amount: CGFloat, dark: CGFloat) -> Color {
        Color(uiColor:UIColor { style in
            let night = style.userInterfaceStyle == .dark
            let value = night ? deep : light, m = night ? dark : amount
            func channel(_ n:Int)->CGFloat {
                (night ? 0.042 : 1)*(1-m) + CGFloat(n&255)/255*m
            }
            return UIColor(red:channel(value>>16),green:channel(value>>8),blue:channel(value),alpha:1)
        })
    }
    var surface: Color { wash(0.046,dark:0.36) }
    var ground: Color { wash(0.14,dark:0.17) }
    var radius: CGFloat {
        switch key {
        case "flag","national","labour","temple","culture": return 12
        case "rose","pink","balloon","lotus": return 26
        default: return 19
        }
    }
}
struct PaintedSky: View {
    let event: Festival
    var motion = false
    @Environment(\.accessibilityReduceMotion) private var reduced
    @State private var lifted = false
    var body: some View {
        GeometryReader { geo in
            ZStack {
                event.base
                if let picture = event.picture {
                    Image(uiImage:picture).resizable().scaledToFill()
                        .frame(width:geo.size.width,height:geo.size.height)
                        .scaleEffect(motion && !reduced && lifted ? 1.045 : 1,anchor:.trailing)
                        .animation(motion && !reduced ? .easeInOut(duration:9).repeatForever(autoreverses:true) : nil,value:lifted)
                }
                LinearGradient(colors:[.black.opacity(0.58),.black.opacity(0.04)],startPoint:.leading,endPoint:.trailing)
                LinearGradient(colors:[.black.opacity(0.29),.clear,.black.opacity(0.18)],startPoint:.top,endPoint:.bottom)
            }.frame(width:geo.size.width,height:geo.size.height).clipped()
        }.allowsHitTesting(false).accessibilityHidden(true).onAppear { lifted = motion && !reduced }
    }
}
struct SeasonalSurface: View {
    @Environment(\.holidayDay) var day
    var body: some View {
        if let e = Festival.active(day) {
            ZStack(alignment:.bottom) {
                LinearGradient(colors:[e.wash(0.23,dark:0.42),e.ground,e.wash(0.2,dark:0.35)],startPoint:.topLeading,endPoint:.bottomTrailing)
                PaintedSky(event:e).frame(height:310).opacity(0.19)
                    .mask(LinearGradient(colors:[.clear,.black],startPoint:.top,endPoint:.bottom))
            }.ignoresSafeArea()
        } else { Color(uiColor:.systemGroupedBackground).ignoresSafeArea() }
    }
}
struct SeasonalPanel: ViewModifier {
    @Environment(\.holidayDay) var day
    func body(content:Content)->some View {
        let e = Festival.active(day)
        let shape = RoundedRectangle(cornerRadius:e?.radius ?? 20,style:.continuous)
        content.padding(16).frame(maxWidth:.infinity,alignment:.leading)
            .background(e?.surface ?? Color(uiColor:.secondarySystemGroupedBackground),in:shape)
            .overlay(shape.strokeBorder(e?.tint.opacity(0.22) ?? .clear,lineWidth:1))
            .shadow(color:e?.base.opacity(0.09) ?? .clear,radius:8,y:4)
    }
}
struct SeasonalScreen: ViewModifier {
    @Environment(\.holidayDay) var day
    func body(content:Content)->some View {
        let e = Festival.active(day)
        let bar = e?.wash(0.09,dark:0.39) ?? Color(uiColor:.systemGroupedBackground)
        content.scrollContentBackground(.hidden).background(SeasonalSurface())
            .toolbarBackground(bar,for:.navigationBar,.tabBar)
            .toolbarBackground(.visible,for:.navigationBar,.tabBar)
    }
}
struct SeasonalRows: ViewModifier {
    @Environment(\.holidayDay) var day
    func body(content:Content)->some View {
        let e = Festival.active(day)
        content.listRowBackground(e?.surface ?? Color(uiColor:.secondarySystemGroupedBackground))
            .listRowSeparatorTint(e?.tint.opacity(0.24))
    }
}
struct SeasonTitle: View {
    @Environment(\.holidayDay) var day
    var body: some View {
        if let event = Festival.active(day) {
            VStack(alignment:.leading,spacing:4) {
                Text(day == event.end ? "HÔM NAY  ·  \(event.stamp)" : "\(event.stamp)  ·  CÒN \(event.end-day) NGÀY")
                    .font(.caption2.bold()).tracking(1.4).foregroundStyle(event.highlight)
                Text(event.title).font(.system(.title2,design:.rounded,weight:.bold)).foregroundStyle(.white)
            }.shadow(color:.black.opacity(0.45),radius:4,y:2)
        }
    }
}
struct SectionScene: View {
    @Environment(\.holidayDay) var day
    var body: some View {
        if let e = Festival.active(day) {
            InteractiveSeason().padding(18).frame(maxWidth:.infinity,minHeight:110,alignment:.bottomLeading)
                .background(PaintedSky(event:e)).clipShape(RoundedRectangle(cornerRadius:e.radius))
                .listRowInsets(EdgeInsets()).listRowBackground(Color.clear)
        }
    }
}

struct HolidayGallery: View {
    @Environment(\.accessibilityReduceMotion) var reduced
    @Environment(\.dismiss) var dismiss
    @Environment(\.holidayDay) var day
    @State private var selected = ""
    var body: some View {
        let year = Date(timeIntervalSince1970:Double(day)*86400).vn("yyyy")
        let days = 86400.0
        let items = Festival.calendar.filter { item in
            guard abs(item.end-day) < 367 else { return false }
            return Date(timeIntervalSince1970:Double(item.end)*days).vn("yyyy") == year
        }
        let current = items.first { $0.key == selected } ?? items.first
        NavigationStack {
            ScrollViewReader { reader in
            ScrollView {
                VStack(alignment:.leading,spacing:16) {
                    Color.clear.frame(height:1).id("gallery-top")
                    if let event = current {
                        PaintedSky(event:event,motion:true)
                            .aspectRatio(2.4,contentMode:.fit)
                            .clipShape(RoundedRectangle(cornerRadius:20))
                            .id(event.key).transition(.opacity).animation(reduced ? nil : .easeInOut(duration:0.25),value:selected)
                        Text(event.title).font(.title2.bold())
                        Text("Ngày \(event.stamp)/\(year) · Xem trước").font(.subheadline).foregroundStyle(.secondary)
                    }
                    Text("Chọn một dịp để xem tranh. Giao diện tự đổi theo giờ Việt Nam và ưu tiên ngày lễ gần nhất.").font(.subheadline)
                    LazyVGrid(columns:[GridItem(.adaptive(minimum:138),spacing:12)],spacing:12) {
                        ForEach(items,id:\.key) { event in
                            Button {
                                selected = event.key
                                withAnimation(reduced ? nil : .easeInOut(duration:0.26)) {
                                    reader.scrollTo("gallery-top",anchor:.top)
                                }
                            } label: {
                                VStack(alignment:.leading,spacing:3) {
                                    Text(event.stamp).font(.caption.bold()).foregroundStyle(event.highlight)
                                    Text(event.title).font(.subheadline.bold()).foregroundStyle(.white)
                                }.padding(11).frame(maxWidth:.infinity,minHeight:76,alignment:.leading)
                                    .background(event.base,in:RoundedRectangle(cornerRadius:14))
                                    .overlay(RoundedRectangle(cornerRadius:14).strokeBorder(current?.key == event.key ? event.highlight : Color.clear,lineWidth:3))
                            }.buttonStyle(.plain)
                        }
                    }
                }.padding(16)
            }.modifier(SeasonalScreen()).navigationTitle("Lịch chủ đề").navigationBarTitleDisplayMode(.inline)
                .toolbar { Button("Xong") { dismiss() } }
            }
        }.onAppear { selected = Festival.active(day)?.key ?? "" }
    }
}
struct InteractiveSeason: View {
    @Environment(\.holidayDay) var day
    @State private var gallery = false
    @Environment(\.accessibilityReduceMotion) var reduced
    var body: some View {
        if let event = Festival.active(day) {
            Button { gallery = true } label: {
                HStack {
                    SeasonTitle()
                    Image(systemName:"sparkles").foregroundStyle(event.highlight)
                        .symbolEffect(.bounce,options:.nonRepeating,value:reduced ? false : gallery)
                }.frame(minHeight:44).contentShape(Rectangle())
            }.buttonStyle(.plain).accessibilityHint("Xem tranh các ngày lễ")
                .sheet(isPresented:$gallery){HolidayGallery()}
        }
    }
}
