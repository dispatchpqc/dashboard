import SwiftUI
import UniformTypeIdentifiers

private let amber = Color(red:1,green:0.72,blue:0.29)
private let navy = Color(red:0.05,green:0.12,blue:0.23)
private let paper = Color(uiColor:.secondarySystemGroupedBackground)
private let canvas = Color(uiColor:.systemGroupedBackground)
private let formats = ["xlsx","xls","csv"].compactMap { UTType(filenameExtension:$0) }
private let accent = Color(red:0.84,green:0.22,blue:0.17)
extension View {
    func panel() -> some View {
        self.modifier(SeasonalPanel())
    }
}
@main struct WorkHubApp: App {
    @StateObject private var hub = Hub()
    @Environment(\.scenePhase) private var phase
    @AppStorage("palette") private var palette = 0
    @State private var day = Festival.today
    var holiday: Festival? { Festival.active(day) }
    @State private var pending: URL?
    var body: some Scene {
        WindowGroup {
            ZStack {
                SeasonalSurface()
                if hub.locked {
                    if let event = holiday {
                        PaintedSky(event:event,motion:true).ignoresSafeArea()
                    }
                    VStack(spacing:20) {
                        Image(systemName:"lock.shield.fill").font(.system(size:54)).foregroundStyle(holiday?.tint ?? accent)
                        Text("WorkHub").font(.largeTitle.bold())
                        Button("Mở khóa") { Task { await hub.unlock() } }.buttonStyle(.borderedProminent)
                    }.panel().padding(32)
                } else {
                    TabView(selection:$hub.tab) {
                        Dashboard().tabItem { Label("Tổng quan",systemImage:"square.grid.2x2.fill") }.tag(0)
                        Board().tabItem { Label("Chuyến bay",systemImage:"airplane") }.tag(1)
                        Schedule().tabItem { Label("Lịch trực",systemImage:"calendar") }.tag(2)
                        Preferences().tabItem { Label("Cài đặt",systemImage:"gearshape.fill") }.tag(3)
                    }
                }
                if hub.busy { ProgressView("Đang đọc dữ liệu…").padding(24).background(.regularMaterial,in:RoundedRectangle(cornerRadius:18)) }
                if phase != .active { SeasonalSurface().overlay(Image(systemName:"airplane").font(.largeTitle)) }
            }
            .environmentObject(hub).environment(\.holidayDay,day).tint(holiday?.tint ?? accent)
            .onReceive(Timer.publish(every:15,on:.main,in:.common).autoconnect()) { _ in if phase == .active { day = Festival.today } }
            .preferredColorScheme(palette==1 ? .light : palette==2 ? .dark : nil)
            .alert("WorkHub", isPresented:Binding(get:{hub.message != nil},set:{if !$0 {hub.message=nil}})) {
                Button("Đóng",role:.cancel) {}
            } message:{Text(hub.message ?? "")}
            .onOpenURL { url in if url.isFileURL { pending=url } }
            .onChange(of:phase) { _,p in
                if p == .active { day = Festival.today }
                if p == .background && UserDefaults.standard.bool(forKey:"lock") { hub.locked=true }
            }
            .task(id:"\(phase)-\(hub.locked)-\(pending?.absoluteString ?? "")") {
                guard phase == .active, !hub.locked else { return }
                if let url=pending {
                    await hub.load(url)
                    pending=nil
                    return
                }
                #if targetEnvironment(simulator)
                if ProcessInfo.processInfo.environment["WH_DEMO"] == "1" && hub.sheet == nil {
                    await hub.load(nil)
                }
                #endif
                await hub.restore()
                while !Task.isCancelled {
                    await hub.refresh()
                    if hub.tab < 2 { await hub.updateLive() }
                    try? await Task.sleep(nanoseconds:30_000_000_000)
                }
            }
        }
    }
}
struct ImportButton: View {
    @EnvironmentObject var hub: Hub
    @State private var choosing=false
    var compact=false
    var body: some View {
        Button { choosing=true } label:{
            if compact { Image(systemName:"square.and.arrow.down").frame(width:44,height:44).contentShape(Rectangle()).accessibilityLabel("Nhập CREWLIST") }
            else { Label("Mở CREWLIST",systemImage:"folder.fill").font(.headline).frame(maxWidth:.infinity).padding(.vertical,7) }
        }
        .disabled(hub.busy)
        .fileImporter(isPresented:$choosing,allowedContentTypes:formats) { result in
            if case let .success(url)=result { Task { await hub.load(url) } }
        }
    }
}
struct FlightHero: View {
    @Environment(\.holidayDay) private var day
    var flight: Flight?
    var demo: Bool
    var body: some View {
        VStack(alignment:.leading,spacing:18) {
            HStack {
                Label(demo ? "MINH HỌA" : "BRIEFING",systemImage:"airplane.departure")
                    .font(.caption.bold()).tracking(1.3).foregroundStyle(Festival.active(day)?.highlight ?? amber)
                Spacer()
                Text(Date().vn("dd/MM/yyyy")).font(.caption.monospacedDigit())
            }
            if let f=flight,let brief=f.brief {
                HStack {
                    Text(f.from).lineLimit(1).fixedSize()
                    Rectangle().fill(.white.opacity(0.35)).frame(height:1)
                    Image(systemName:"airplane").font(.title2).foregroundStyle(Festival.active(day)?.highlight ?? amber)
                    Rectangle().fill(.white.opacity(0.35)).frame(height:1)
                    Text(f.to).lineLimit(1).fixedSize()
                }.font(.system(size:32,weight:.bold,design:.rounded))
                HStack {
                    Text("9G"+f.number).fontWeight(.bold)
                    Text(f.reg).foregroundStyle(.white.opacity(0.76))
                    Spacer()
                    Text("STD " + f.start.vn("HH:mm")).monospacedDigit()
                }.font(.subheadline)
                Divider().overlay(.white.opacity(0.3))
                HStack(alignment:.bottom) {
                    VStack(alignment:.leading,spacing:4) {
                        Text("Briefing · giờ VN").font(.caption)
                        Text(brief.vn("HH:mm")).font(.title.bold())
                    }
                    Spacer()
                    if brief > Date() {
                        Text(timerInterval:Date.distantPast...brief,countsDown:true)
                            .font(.title2.bold().monospacedDigit()).multilineTextAlignment(.trailing).foregroundStyle(Festival.active(day)?.highlight ?? amber)
                    } else { Text("Đã đến giờ").font(.headline).foregroundStyle(Festival.active(day)?.highlight ?? amber) }
                }
            } else {
                Text("Sẵn sàng cho ca trực").font(.title.bold())
                Text("Mở lịch bay từ Tệp trên iPhone hoặc chọn OneDrive trong trình chọn tệp.").font(.subheadline).foregroundStyle(.white.opacity(0.85))
            }
        }.padding(20).foregroundStyle(.white).background(
            LinearGradient(colors:[Festival.active(day)?.base ?? navy, Festival.active(day) == nil ? Color(red:0.10,green:0.25,blue:0.41) : Color.black.opacity(0.84)],startPoint:.topLeading,endPoint:.bottomTrailing),
            in:RoundedRectangle(cornerRadius:Festival.active(day)?.radius ?? 25,style:.continuous))
    }
}
struct Dashboard: View {
    @Environment(\.holidayDay) private var day
    private var festival: Festival? { Festival.active(day) }
    @EnvironmentObject var hub: Hub
    var next: Flight? { hub.flights.first { $0.brief != nil && $0.start>Date() } }
    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(alignment:.leading,spacing:16) {
                    VStack(alignment:.leading,spacing:26) {
                        HStack {
                            Image(systemName:"airplane.departure").font(.headline).foregroundStyle(festival?.highlight ?? amber).frame(width:36,height:36).background(navy.opacity(0.76),in:RoundedRectangle(cornerRadius:10))
                            Text("WorkHub").font(.title.bold())
                            Spacer()
                            Text(hub.station).font(.caption.bold()).padding(9).background(festival == nil ? accent.opacity(0.12) : navy.opacity(0.68),in:Capsule())
                            ImportButton(compact:true).tint(festival == nil ? accent : Color.white).background(festival == nil ? Color.clear : navy.opacity(0.68),in:Circle())
                        }
                        InteractiveSeason()
                    }.foregroundStyle(festival == nil ? Color.primary : Color.white)
                        .padding(.horizontal,16).padding(.top,14).padding(.bottom,festival == nil ? 0 : 48)
                        .background { if let event = festival { PaintedSky(event:event,motion:true).ignoresSafeArea(edges:.top) } }
                        .padding(.horizontal,-16).padding(.top,-16).padding(.bottom,festival == nil ? 0 : -42)
                    if let f=next {
                        NavigationLink { FlightInfo(id:f.id) } label:{ FlightHero(flight:f,demo:hub.demo) }.buttonStyle(.plain)
                    } else if hub.sheet == nil {
                        FlightHero(flight:nil,demo:false)
                    } else {
                        Label(hub.role=="ALL" ? "Chọn CP+ hoặc CM để xem briefing." : "Không còn briefing sắp tới trong bảng này.",systemImage:"clock").panel()
                    }
                    if let sheet=hub.sheet {
                        #if targetEnvironment(simulator)
                        if hub.demo {
                            Color.clear.frame(height:0).onAppear {
                                try? Data((festival?.key ?? "normal").utf8).write(to:FileManager.default.temporaryDirectory.appendingPathComponent("dashboard-ready"))
                            }
                        }
                        #endif
                        VStack(alignment:.leading,spacing:6) {
                            Text(hub.filename).font(.subheadline.bold()).lineLimit(2)
                            Text("\(sheet.count) chuyến trong tệp · \(hub.flights.count) đang xem").font(.caption).foregroundStyle(.secondary)
                            if sheet.removed>0 { Text("Đã bỏ \(sheet.removed) cột Zulu").font(.caption).foregroundStyle(.secondary) }
                            if !hub.network.isEmpty { Text(hub.network).font(.caption2).foregroundStyle(.secondary) }
                        }.panel()
                        HStack {
                            Text("Sắp khởi hành").font(.headline)
                            Spacer()
                            Button("Tất cả") { hub.tab=1 }.font(.subheadline)
                        }
                        ForEach(hub.flights.filter{$0.start>Date()}.prefix(4)) { FlightCell(f:$0) }
                    } else {
                        ImportButton().buttonStyle(.borderedProminent)
                        Button("Xem dữ liệu minh họa") { Task { await hub.load(nil) } }.frame(maxWidth:.infinity)
                        VStack(alignment:.leading,spacing:12) {
                            Label("Excel và CSV",systemImage:"doc.text").font(.headline)
                            Text("Trong Outlook, lưu tệp đính kèm vào Tệp rồi mở tại đây. WorkHub chọn giờ Local khi có hai bộ giờ và luôn giữ cột DATE đầu tiên.")
                            Text("Tệp được xử lý trên iPhone.").foregroundStyle(.secondary)
                        }.font(.subheadline).panel()
                    }
                }.padding(16)
            }.modifier(SeasonalScreen()).toolbar(.hidden,for:.navigationBar)
        }
    }
}
struct FlightCell: View {
    @Environment(\.dynamicTypeSize) private var textSize
    let f: Flight
    var body: some View {
        NavigationLink { FlightInfo(id:f.id) } label:{
            VStack(alignment:.leading,spacing:10) {
                HStack {
                    Text("9G"+f.number).font(.headline.bold())
                    Text(f.reg).font(.caption).foregroundStyle(.secondary)
                    Spacer()
                    Text(f.start.vn("dd/MM · HH:mm")).font(.subheadline.bold().monospacedDigit())
                    Image(systemName:"chevron.right").font(.caption2.bold()).foregroundStyle(.tertiary)
                }
                let statusLayout = textSize.isAccessibilitySize ? AnyLayout(VStackLayout(alignment:.leading)) : AnyLayout(HStackLayout())
                statusLayout {
                    VStack(alignment:.leading,spacing:5) {
                        Text(f.from+" → "+f.to).font(.system(size:17,weight:.bold,design:.rounded))
                        Text(f.brief.map{"BRF "+$0.vn("HH:mm")} ?? "Chặng nối").font(.caption).foregroundStyle(.secondary)
                    }
                    Spacer(minLength:4)
                    VStack(alignment:.leading,spacing:3) {
                        Label(f.status,systemImage:f.estimate ? "circle" : "circle.fill")
                            .foregroundStyle(f.color).font(.caption.bold())
                        Text(f.detail).font(.caption2).foregroundStyle(.secondary)
                    }.lineLimit(textSize.isAccessibilitySize ? nil : 2).minimumScaleFactor(0.83).padding(.horizontal,9).padding(.vertical,5).frame(width:textSize.isAccessibilitySize ? nil : 158,alignment:.leading).frame(minHeight:49,alignment:.leading)
                        .background(f.color.opacity(0.10),in:RoundedRectangle(cornerRadius:12))
                }
            }.panel()
        }.buttonStyle(.plain)
    }
}
struct Board: View {
    @EnvironmentObject var hub: Hub
    @State var query=""
    @State var waiting=false
    var results:[Flight] {
        hub.flights.filter { f in
            (!waiting || f.waiting) && (query.isEmpty || ([f.number,f.reg,f.from,f.to]+f.crew).joined(separator:" ").localizedCaseInsensitiveContains(query))
        }
    }
    var body: some View {
        NavigationStack {
            ScrollView {
                LazyVStack(spacing:12) {
                    SectionScene()
                    if hub.sheet==nil { ImportButton().buttonStyle(.borderedProminent) }
                    else {
                        Picker("Vai trò",selection:$hub.role) {
                            Text("CP+ / FO").tag("CP"); Text("CM / CA").tag("CM"); Text("Toàn bộ").tag("ALL")
                        }.pickerStyle(.segmented)
                        HStack {
                            if hub.role != "ALL" {
                                Menu {
                                    ForEach(hub.sheet?.stations ?? [],id:\.self) { st in Button(st){hub.station=st} }
                                } label:{ Label(hub.station,systemImage:"mappin.and.ellipse") }
                            }
                            Spacer()
                            Button { waiting.toggle() } label:{ Label("Chờ tàu",systemImage:waiting ? "checkmark.circle.fill" : "circle") }
                        }.font(.subheadline.bold()).panel()
                        Text("\(results.count) chuyến · Giờ Việt Nam" + (hub.demo ? " · Minh họa":"")).font(.caption).foregroundStyle(.secondary).frame(maxWidth:.infinity,alignment:.leading)
                        if results.isEmpty { ContentUnavailableView("Không có chuyến phù hợp",systemImage:"airplane") }
                        ForEach(results){ FlightCell(f:$0) }
                    }
                }.padding(16)
            }.modifier(SeasonalScreen()).navigationTitle("Chuyến bay").navigationBarTitleDisplayMode(.inline)
                .toolbar{ ToolbarItem(placement:.topBarTrailing){ImportButton(compact:true)} }
                .searchable(text:$query,prompt:"Chuyến, tàu, sân bay, tổ bay")
                .onChange(of:hub.role){ _,_ in Task { await hub.refresh() } }
                .onChange(of:hub.station){ _,_ in Task { await hub.refresh() } }
                .refreshable { await hub.refresh(); await hub.updateLive() }
        }
    }
}
struct FlightInfo: View {
    @EnvironmentObject var hub: Hub
    let id: String
    var body: some View {
        if let f=hub.flights.first(where:{$0.id==id}) {
            List {
                SectionScene()
                Section("9G"+f.number+"  ·  "+f.reg) {
                    Text(f.from+"  →  "+f.to).font(.title.bold())
                    LabeledContent("STD",value:f.start.vn("dd/MM HH:mm"))
                    LabeledContent("STA",value:f.end.vn("dd/MM HH:mm"))
                    if let b=f.brief {
                        LabeledContent("Briefing",value:b.vn("dd/MM HH:mm"))
                        if !hub.demo && (hub.alerts.contains(id) || b.timeIntervalSinceNow>600) {
                            Button(hub.alerts.contains(id) ? "Hủy nhắc" : "Nhắc trước briefing 10 phút") { Task{await hub.remind(f)} }
                        }
                    }
                }.modifier(SeasonalRows())
                Section("Trạng thái") {
                    Text(f.status).foregroundStyle(f.color).bold()
                    Text(f.detail)
                    if let date=f.checked { Text("Tra ADS-B lúc "+date.vn("HH:mm:ss")).font(.caption) }
                    if let url=f.radar { Link("Xem "+f.target+" trên Flightradar24",destination:url) }
                    Text("Giờ Việt Nam. Dữ liệu theo lịch là dự kiến. Vị trí mặt đất không xác nhận tàu sẵn sàng.").font(.caption).foregroundStyle(.secondary)
                }.modifier(SeasonalRows())
                Section("Các chặng trước · "+f.reg) {
                    if f.route.isEmpty { Text("Không tìm thấy chặng nối").foregroundStyle(.secondary) }
                    ForEach(f.route,id:\.start){ leg in
                        HStack { Text(leg.number).bold(); Text(leg.from+" → "+leg.to); Spacer(); Text(leg.start.vn("dd/MM HH:mm")).font(.caption.monospacedDigit()) }
                    }
                }.modifier(SeasonalRows())
                Section("Tổ bay") { ForEach(f.crew.indices,id:\.self){i in Text(f.crew[i]).font(.subheadline)} }.modifier(SeasonalRows())
            }.modifier(SeasonalScreen()).navigationTitle("Chi tiết chuyến").navigationBarTitleDisplayMode(.inline)
        } else { ContentUnavailableView("Đã đổi bảng chuyến",systemImage:"arrow.clockwise") }
    }
}

struct Schedule: View {
    @EnvironmentObject var hub: Hub
    @State private var period = Date().addingTimeInterval(Date().vn("dd") >= "26" ? 604800 : 0)
    @State private var picking = false
    @State private var query = ""
    var body: some View {
        NavigationStack {
            List {
                SectionScene()
                Section("Kỳ lịch trực") {
                    DatePicker("Chọn tháng",selection:$period,displayedComponents:.date)
                    Button("Lấy lịch tháng " + period.vn("MM/yyyy")) {
                        Task { await hub.fetchRoster(period) }
                    }
                    Button("Mở tệp lịch trực") { picking = true }
                }.disabled(hub.busy).modifier(SeasonalRows())
                LeaveActions(period:period)
                if let r = hub.roster, r.month == Int(period.vn("M")), r.year == Int(period.vn("yyyy")) {
                    Section("Lịch tháng \(r.month)/\(String(r.year))") {
                        ForEach(r.employees.filter { query.isEmpty || ($0.name+" "+$0.id+" "+$0.dept).localizedStandardContains(query) },id:\.key) { p in
                            NavigationLink {
                                List(r.dates.indices,id:\.self) { i in
                                    LabeledContent(r.dates[i],value:i < p.shifts.count ? p.shifts[i] : "")
                                        .foregroundStyle(r.dates[i] == Date().vn("yyyy-MM-dd") ? (Festival.active(Festival.today)?.tint ?? accent) : Color.primary).modifier(SeasonalRows())
                                }.modifier(SeasonalScreen()).navigationTitle(p.name).navigationBarTitleDisplayMode(.inline)
                            } label: {
                                VStack(alignment:.leading) {
                                    Text(p.name).bold()
                                    Text(p.id+"  "+p.dept).font(.caption).foregroundStyle(.secondary)
                                }
                            }
                        }
                    }.modifier(SeasonalRows())
                }
            }.modifier(SeasonalScreen()).navigationTitle("Lịch trực").searchable(text:$query,prompt:"Tên, mã hoặc bộ phận")
            .fileImporter(isPresented:$picking,allowedContentTypes:formats) { result in
                do { let file = try result.get(); Task { await hub.load(file,rosterPeriod:period) } }
                catch { hub.message = error.localizedDescription }
            }
        }
    }
}

struct Preferences: View {
    @EnvironmentObject var hub: Hub
    @AppStorage("palette") var palette = 0
    @AppStorage("lock") var lock = false
    @State private var confirm = false
    @State private var showGallery = false
    var body: some View {
        NavigationStack {
            Form {
                SectionScene()
                Section("Giao diện") {
                    Picker("Chủ đề",selection:$palette) {
                        Text("Tự động").tag(0)
                        Text("Sáng").tag(1)
                        Text("Tối").tag(2)
                    }.pickerStyle(.segmented)
                }.modifier(SeasonalRows())
                Section {
                    Toggle("Tra cứu ADS-B",isOn:$hub.tracking)
                    if !hub.network.isEmpty { Text(hub.network).font(.caption) }
                    Link("adsb.lol · ODbL",destination:URL(string:"https://www.adsb.lol/")!)
                } footer: {
                    Text("Khi mở Tổng quan hoặc Chuyến bay, ứng dụng có thể gửi số đăng ký tàu hoặc số hiệu chuyến để tra cứu. Dữ liệu có thể chậm hoặc thiếu. Trạng thái theo lịch chỉ là dự kiến.")
                }.modifier(SeasonalRows())
                Section {
                    Toggle("Khóa khi rời ứng dụng",isOn:Binding(get:{lock},set:{ enabled in
                        if enabled { Task { await hub.unlock(enable:true) } } else { lock = false }
                    }))
                    Button("Xóa dữ liệu trên máy",role:.destructive) { confirm = true }.disabled(hub.busy)
                } footer: { Text("CREWLIST được lưu trên iPhone. Xóa dữ liệu sẽ hủy các nhắc briefing trong WorkHub.") }.modifier(SeasonalRows())
                Button("Xem bộ sưu tập chủ đề") { showGallery = true }.modifier(SeasonalRows())
                LabeledContent("WorkHub cho iPhone",value:"1.3.1").modifier(SeasonalRows())
            }.modifier(SeasonalScreen()).navigationTitle("Cài đặt")
            .sheet(isPresented:$showGallery) { HolidayGallery() }
            .confirmationDialog("Xóa dữ liệu WorkHub?",isPresented:$confirm,titleVisibility:.visible) {
                Button("Xóa dữ liệu",role:.destructive) { hub.clear() }
            }
        }
    }
}

