import SwiftUI
import JavaScriptCore
import UserNotifications
import LocalAuthentication

struct Leg: Codable {
    let number, from, to: String
    let start: Date
}
struct Flight: Codable, Identifiable {
    let id, number, reg, from, to, status, kind, detail, query, target: String
    let estimate, waiting, eligible, live: Bool
    let start, end: Date
    let brief, checked: Date?
    let crew: [String]
    let route: [Leg]
    var color: Color {
        switch kind {
        case "air": return .blue
        case "ready","done": return .green
        case "wait": return .orange
        default: return .secondary
        }
    }
    var radar: URL? {
        let code = target.filter { $0.isLetter || $0.isNumber }
        return URL(string: "https://www.flightradar24.com/" + (live ? "SPQ" : "data/flights/9g") + code)
    }
}
struct Sheet: Codable {
    let count, removed: Int
    let stations: [String]
}
struct Person: Codable, Identifiable {
    let key: Int
    let name, id, dept: String
    let shifts: [String]
}
struct Roster: Codable {
    let year, month: Int
    let employees: [Person]
    let dates: [String]
}
struct Issue: LocalizedError {
    let text: String
    init(_ text: String) { self.text = text }
    var errorDescription: String? { text }
}
extension Date {
    var ms: Double { timeIntervalSince1970 * 1000 }
    func vn(_ pattern: String) -> String {
        let f = DateFormatter()
        f.locale = Locale(identifier: "vi_VN")
        f.timeZone = TimeZone(identifier: "Asia/Ho_Chi_Minh")
        f.dateFormat = pattern
        return f.string(from: self)
    }
}
actor Engine {
    private let js = JSContext()!
    private var loaded = false
    func call<T: Decodable>(_ name: String, _ args: [Any], as: T.Type) throws -> T {
        if !loaded {
            for file in ["xlsx.full.min","Engine","Bridge"] {
                guard let url = Bundle.main.url(forResource: file, withExtension: "js") else { throw Issue("Thiếu mô-đun " + file) }
                js.evaluateScript(try String(contentsOf: url, encoding: .utf8))
                if let err = js.exception { throw Issue(err.toString()) }
            }
            loaded = true
        }
        js.exception = nil
        let result = js.objectForKeyedSubscript(name)?.call(withArguments: args)
        if let err = js.exception { throw Issue(err.toString()) }
        guard let text = result?.toString() else { throw Issue("Không đọc được dữ liệu.") }
        let decoder = JSONDecoder()
        decoder.dateDecodingStrategy = .millisecondsSince1970
        return try decoder.decode(T.self, from: Data(text.utf8))
    }
    func open(_ url: URL) throws -> Data {
        let scoped = url.startAccessingSecurityScopedResource()
        defer { if scoped { url.stopAccessingSecurityScopedResource() } }
        let limit = 6 * 1024 * 1024
        if (try url.resourceValues(forKeys: [.fileSizeKey]).fileSize ?? 0) > limit { throw Issue("Tệp vượt quá 6 MB.") }
        let data = try Data(contentsOf: url)
        guard data.count <= limit else { throw Issue("Tệp vượt quá 6 MB.") }
        return data
    }
}
@MainActor final class Hub: ObservableObject {
    let engine = Engine()
    @Published var flights: [Flight] = []
    @Published var sheet: Sheet?
    @Published var filename = ""
    @Published var role = "CP"
    @Published var station = "PQC"
    @Published var demo = false
    @Published var busy = false
    @Published var message: String?
    @Published var showWaiting=false
    @Published var roster: Roster?
    @Published var alerts = Set<String>()
    @Published var network = ""
    @Published var tab = 0
    @Published var locked = UserDefaults.standard.bool(forKey: "lock")
    @Published var tracking = UserDefaults.standard.bool(forKey: "tracking") {
        didSet { UserDefaults.standard.set(tracking, forKey:"tracking") }
    }
    var revision = 0
    private var syncing = false
    private var pauseUntil = Date.distantPast
    private var authenticating = false
    private var stored: URL {
        FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0].appendingPathComponent("Crew")
    }
    func unlock(enable: Bool = false) async {
        guard !authenticating else { return }
        authenticating = true
        defer { authenticating = false }
        do {
            let ctx = LAContext()
            if try await ctx.evaluatePolicy(.deviceOwnerAuthentication, localizedReason: "Mở dữ liệu điều phối WorkHub") {
                if enable { UserDefaults.standard.set(true, forKey:"lock") }
                locked = false
            }
        } catch { message = "Không thể xác thực. Hãy thử lại bằng Face ID hoặc mật mã iPhone." }
    }
    func restore() async {
        guard sheet == nil, !locked, !busy, FileManager.default.fileExists(atPath: stored.path) else { return }
        await load(stored, restoring: true)
    }
    func load(_ url: URL?, restoring: Bool = false, rosterPeriod: Date? = nil) async {
        guard !busy, !locked else { return }
        busy = true
        defer { busy = false }
        do {
            let bytes = try await read(url)
            if let period = rosterPeriod, let data = bytes {
                try await setRoster(data, period)
                return
            }
            let info: Sheet
            if let data = bytes {
                info = try await engine.call("loadCrew",[data.base64EncodedString()],as: Sheet.self)
            } else {
                info = try await engine.call("demoCrew",[Date().ms],as: Sheet.self)
            }
            revision += 1
            demo = url == nil
            sheet = info
            network = ""
            filename = restoring ? "CREWLIST đã lưu" : url?.lastPathComponent ?? "Dữ liệu minh họa"
            if !info.stations.contains(station) { station = info.stations.contains("PQC") ? "PQC" : info.stations.first ?? "PQC" }
            flights = []
            await refresh()
            if !restoring {
                UNUserNotificationCenter.current().removeAllPendingNotificationRequests()
                alerts.removeAll()
                if let data = bytes {
                    try FileManager.default.createDirectory(at: stored.deletingLastPathComponent(),withIntermediateDirectories:true)
                    try data.write(to: stored,options:[.atomic,.completeFileProtection])
                    var link = stored
                    var values = URLResourceValues()
                    values.isExcludedFromBackup = true
                    try link.setResourceValues(values)
                }
            }
            await updateAlerts()
        } catch { message = error.localizedDescription }
    }
    private func read(_ url: URL?) async throws -> Data? {
        guard let url else { return nil }
        return try await engine.open(url)
    }
    func refresh() async {
        guard sheet != nil, !locked else { return }
        let rev = revision, mode = role, base = station
        do {
            let rows = try await engine.call("flightsJSON",[mode,base,Date().ms],as:[Flight].self)
            if revision == rev && mode == role && base == station { flights = rows }
        } catch { message = error.localizedDescription }
    }
    func updateLive() async {
        guard tracking, !demo, !locked, !syncing, !busy, Date() > pauseUntil else { return }
        syncing = true
        defer { syncing = false }
        let rev = revision
        var seen = Set<String>()
        let due = flights.filter { $0.eligible && Date().timeIntervalSince($0.checked ?? .distantPast) >= 120 }
            .sorted { ($0.checked ?? .distantPast) < ($1.checked ?? .distantPast) }
        for f in due {
            guard !Task.isCancelled, !locked, tracking, revision == rev, !busy, seen.count < 6 else { break }
            guard seen.insert(f.query).inserted else { continue }
            let path = f.query.hasPrefix("reg/") ? f.query : "callsign/" + f.query
            guard let url = URL(string:"https://api.adsb.lol/v2/" + path) else { continue }
            do {
                var req = URLRequest(url:url, cachePolicy:.reloadIgnoringLocalCacheData,timeoutInterval:10)
                req.httpShouldHandleCookies = false
                let (data,response) = try await URLSession.shared.data(for:req)
                guard let http = response as? HTTPURLResponse, http.statusCode == 200 else { throw Issue("ADS-B gián đoạn") }
                guard revision == rev, !busy, !locked, tracking else { break }
                let _: Bool = try await engine.call("signal",[f.query,String(decoding:data,as:UTF8.self),Date().ms],as:Bool.self)
                network = "Tra ADS-B lúc " + Date().vn("HH:mm:ss")
                await refresh()
                try await Task.sleep(nanoseconds: 1_200_000_000)
            } catch {
                if !Task.isCancelled {
                    pauseUntil = Date().addingTimeInterval(300)
                    network = "ADS-B gián đoạn · thử lại " + pauseUntil.vn("HH:mm")
                }
                break
            }
        }
    }
    func updateAlerts() async {
        let pending = await UNUserNotificationCenter.current().pendingNotificationRequests()
        alerts = Set(pending.map { $0.identifier })
    }
    func remind(_ flight: Flight) async {
        let center = UNUserNotificationCenter.current()
        if alerts.contains(flight.id) {
            center.removePendingNotificationRequests(withIdentifiers:[flight.id])
            alerts.remove(flight.id)
            return
        }
        guard let time = flight.brief, time.timeIntervalSinceNow > 600, !demo else { return }
        do {
            guard try await center.requestAuthorization(options:[.alert,.sound]) else { throw Issue("Hãy cho phép thông báo trong Cài đặt iPhone.") }
            let content = UNMutableNotificationContent()
            content.title = "Briefing • 9G" + flight.number
            content.body = flight.from + " → " + flight.to + " lúc " + time.vn("HH:mm") + " (VN)"
            content.sound = .default
            let trigger = UNTimeIntervalNotificationTrigger(timeInterval:max(1,time.timeIntervalSinceNow-600), repeats:false)
            try await center.add(UNNotificationRequest(identifier:flight.id,content:content,trigger:trigger))
            await updateAlerts()
        } catch { message = error.localizedDescription }
    }
    func setRoster(_ data: Data, _ period: Date) async throws {
        guard data.count <= 6*1024*1024 else { throw Issue("Lịch quá lớn.") }
        let y = Int(period.vn("yyyy"))!, m = Int(period.vn("MM"))!
        roster = try await engine.call("loadRoster",[data.base64EncodedString(),y,m],as:Roster.self)
    }
    func fetchRoster(_ period: Date) async {
        guard !busy else { return }
        busy = true
        defer { busy = false }
        roster = nil
        let path = period.vn("yyyy/MM") + ".json"
        let url = URL(string:"https://raw.githubusercontent.com/dispatchpqc/workhub-data/main/data/"+path)!
        do {
            let (data,response) = try await URLSession.ephemeralRoster.data(from:url)
            guard (response as? HTTPURLResponse)?.statusCode == 200, data.count < 5000000 else {throw Issue("Thiếu lịch")}
            let r = try JSONDecoder().decode(Roster.self,from:data)
            var cal = Calendar(identifier:.gregorian)
            cal.timeZone = TimeZone(identifier:"Asia/Ho_Chi_Minh")!
            guard String(r.year)==period.vn("yyyy"), r.month==Int(period.vn("M")),
                  let end = cal.date(from:DateComponents(year:r.year,month:r.month,day:26)),
                  let start = cal.date(byAdding:.month,value:-1,to:end),
                  r.dates == stride(from:start.timeIntervalSince1970,to:end.timeIntervalSince1970,by:86400).map({Date(timeIntervalSince1970:$0).vn("yyyy-MM-dd")}),
                  !r.employees.isEmpty, r.employees.allSatisfy({$0.shifts.count==r.dates.count}) else { throw Issue("Sai kỳ") }
            roster = r
            message = "Đã tải lịch "+period.vn("MM/yyyy")
        } catch { message = "Không tải được lịch tháng này. Bạn có thể mở tệp Excel trong Tệp." }
    }
    func clear() {
        do {
            if FileManager.default.fileExists(atPath:stored.path) { try FileManager.default.removeItem(at:stored) }
            revision += 1
            sheet=nil; flights=[]; roster=nil; demo=false; alerts=[]; filename=""; network=""
            UNUserNotificationCenter.current().removeAllPendingNotificationRequests()
        } catch { message=error.localizedDescription }
    }
}
extension URLSession {
    static let ephemeralRoster = URLSession(configuration:.ephemeral)
}
