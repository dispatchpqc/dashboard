
let rawFlights=[], DAYS=[]; const MIN=60000,liveState=new Map();
function prepareCrewTimes(rows) {
  const norm = v => String(v ?? '').trim().toUpperCase();
  const zone = text => {
    const tag = norm(text).replace(/[^A-Z]/g,'');
    if (/^(LOCAL|LOCALTIME|LCL|LT|L)$/.test(tag)) return 'local';
    if (/^(UTC|ZULU|GMT|Z|UTCTIME|ZULUTIME)$/.test(tag)) return 'utc';
    return '';
  };
  function field(value) {
    const text=norm(value).replace(/[._ -]?[12]$/,'');
    const m=text.match(/DATE|STD|STA/);
    if (!m) return null;
    const rest=text.replace(m[0],'');
    const kind=zone(rest);
    return kind || !/[A-Z]/.test(rest) ? {key:m[0],kind} : null;
  }
  const h=rows.slice(0,10).findIndex(r=>r.some(v=>norm(v)==='FLT') && r.some(v=>field(v)?.key==='DATE'));
  if (h<0) throw Error('Không tìm thấy tiêu đề DATE và FLT');
  const header=rows[h].map(norm);
  const flt=header.indexOf('FLT'), dep=header.indexOf('DEP'), arr=header.indexOf('ARR');
  const cols={DATE:[],STD:[],STA:[]};
  const below=rows[h+1]||[], above=rows[h-1]||[];
  const subheader=!below[flt] || !!zone(below[flt]);
  let group='';
  header.forEach((v,i)=>{
    group=zone(above[i]) || (above[i]?'':group);
    const info=field(v);
    if (!info) return;
    const kind=info.kind || (subheader && zone(below[i])) || group;
    cols[info.key].push({i,kind});
    header[i]=info.key;
  });
  const flights=rows.slice(h+1).filter(r=>r[flt]!=null && norm(r[flt]) && !zone(r[flt]) && r[dep] && r[arr]);
  const mins=v=>{
    const t=parseTime(v);
    return isValidDate(t) ? t.getHours()*60+t.getMinutes() : null;
  };
  const calendar=v=>{
    if (isValidDate(v)) return new Date(v.getFullYear(),v.getMonth(),v.getDate());
    if (typeof v==='number') {
      const d=XLSX.SSF.parse_date_code(v);
      if (d) return new Date(d.y,d.m-1,d.d);
    }
    return parseDate(v);
  };
  function chooseClock(key) {
    const list=cols[key];
    if (list.length<2) return list[0];
    const fail=()=>{throw Error('Không phân biệt được '+key+' Local và Zulu. Kiểm tra tiêu đề cột.');};
    if (list.length!==2) fail();
    const [a,b]=list;
    if (a.kind && a.kind===b.kind) fail();
    if (a.kind || b.kind) return a.kind==='local'||b.kind==='utc' ? a : b;
    let selected;
    for (const r of flights) {
      const x=mins(r[a.i]), y=mins(r[b.i]);
      if (x==null || y==null) continue;
      const diff=(x-y+2160)%1440-720;
      if (diff && (Math.abs(diff)>660 || diff%15)) fail();
      if (!diff) continue;
      const candidate=diff>0?a:b;
      if (selected && candidate!==selected) fail();
      selected=candidate;
    }
    if (selected) return selected;
    fail();
  }
  if (cols.DATE.length>2) throw Error('Có hơn hai cột DATE. Kiểm tra lại tiêu đề.');
  const date=cols.DATE[0], std=chooseClock('STD'), sta=chooseClock('STA');
  if (!std || !date || dep<0 || arr<0) throw Error('Thiếu DATE, STD, DEP hoặc ARR');
  const banner=rows.slice(0,h).flat().map(norm).join(' ');
  const localDefault=cols.STD.length===2 || cols.STA.length===2 ||
    /TIMES? IN (LOCAL|LT|LCL)/.test(banner) || std.kind==='local';
  const local=(c,key)=>c && (cols[key].length===2 || (c.kind ? c.kind==='local' : localDefault));
  const localDate=cols.DATE.length===2 ? localDefault : local(date,'DATE');
  const drop=new Set();
  if (cols.DATE.length===2) drop.add(cols.DATE[1].i);
  for (const [key,c] of Object.entries({STD:std,STA:sta}))
    for (const other of cols[key]) if (other!==c) drop.add(other.i);
  const keep=header.map((_,i)=>i).filter(i=>!drop.has(i));
  const offsets=new Map();
  const hours={TPE:8,HKG:8,PVG:8,KUL:8,SIN:8,ICN:9,NRT:9,KIX:9,SVO:3,NQZ:5,CRZ:5};
  function offset(row,c,key,airport) {
    if (!local(c,key)) return 0;
    const other=cols[key].find(x=>x!==c);
    const clock=mins(row[c.i]), z=other && mins(row[other.i]);
    if (clock!=null && z!=null) {
      const delta=(clock-z+2160)%1440-720;
      if (Math.abs(delta)>660 || delta%15) throw Error('Giờ '+key+' không khớp ở chuyến '+row[flt]);
      return delta;
    }
    if (clock==null) return 0;
    if (DOMESTIC_AIRPORTS.has(airport) || ['BKK','DMK','CGK'].includes(airport)) return 420;
    if (hours[airport]) return hours[airport]*60;
    throw Error('Thiếu múi giờ cho '+airport+' ở chuyến '+row[flt]);
  }
  const cleaned=rows.map((r,i)=>{
    if (i>h && r[flt]!=null && norm(r[flt]) && !zone(r[flt]) && (r[date.i]!=null || drop.size && r[dep] && r[arr])) {
      if (drop.size && (!calendar(r[date.i]) || mins(r[std.i])==null))
        throw Error('Thiếu DATE hoặc STD Local ở dòng '+(i+1));
      offsets.set(i,{dep:offset(r,std,'STD',norm(r[dep])),arr:offset(r,sta,'STA',norm(r[arr])),
        localDate,localStd:local(std,'STD'),date:localDate?calendar(r[date.i]):parseDate(r[date.i])});
    }
    return keep.map(j=>(i===h?header:r)[j]);
  });
  return {rows:cleaned,offsets,removed:drop.size};
}
    function parseTime(val) {
      if (val == null || val === '') return null;
      if (val instanceof Date) return val;
      if (typeof val === 'number') {
        const totalSeconds = Math.round(val * 86400);
        const h = Math.floor(totalSeconds / 3600) % 24;
        const m = Math.floor((totalSeconds % 3600) / 60);
        const s = totalSeconds % 60;
        return new Date(2000, 0, 1, h, m, s);
      }
      const str = String(val).trim();
      const m = str.match(/(\d{1,2}):(\d{2})(?::(\d{2}))?/);
      if (m) return new Date(2000, 0, 1, +m[1], +m[2], +(m[3]||0));
      return null;
    }
    function isValidDate(d) {
      return d instanceof Date && !isNaN(d.getTime());
    }
    function parseDate(val) {
      if (val == null || val === '') return null;
      if (val instanceof Date) return isValidDate(val) ? new Date(val.getFullYear(),val.getMonth(),val.getDate()) : null;
      if (typeof val==='number') {
        const t=XLSX.SSF.parse_date_code(val);
        return t?new Date(t.y,t.m-1,t.d):null;
      }
      const str = String(val).trim();
      let m = str.match(/^(\d{4})[-\/](\d{1,2})[-\/](\d{1,2})/);
      if (m) {
        const y = +m[1], a = +m[2], b = +m[3];
        if (a > 12 && b <= 12) return new Date(y, b - 1, a);
        return new Date(y, a - 1, b);
      }
      m = str.match(/^(\d{1,2})[\/\-.](\d{1,2})[\/\-.](\d{2,4})$/);
      if (m) {
        let day = +m[1], month = +m[2], year = +m[3];
        if (year < 100) year += 2000;
        if (month > 12 && day <= 12) {
          const t = day; day = month; month = t;
        }
        const dt = new Date(year, month - 1, day);
        return isValidDate(dt) ? dt : null;
      }
      const fallback = new Date(str);
      return isValidDate(fallback) ? fallback : null;
    }
    function formatTime(d) {
      if (!isValidDate(d)) return '';
      return String(d.getHours()).padStart(2,'0') + ':' + String(d.getMinutes()).padStart(2,'0');
    }
    function formatDate(d) {
      if (!isValidDate(d)) return '';
      return String(d.getDate()).padStart(2,'0') + '/' +
             String(d.getMonth()+1).padStart(2,'0') + '/' + d.getFullYear();
    }
    const DOMESTIC_AIRPORTS = new Set([
      'HAN','SGN','DAD','PQC','CXR','HUI','HPH','VCA','VII','VDO','DLI','BMV',
      'TBB','CAH','VCL','VCS','DIN','VDH','PXU','UIH','VKG','THD','VTG','NHA'
    ]);
    function brfOffsetMinFor(arr) {
      return DOMESTIC_AIRPORTS.has(String(arr || '').trim().toUpperCase()) ? 85 : 100; // 1h25 / 1h40
    }
    function toLocal(stdDt) {
      if (!stdDt) return { date: null, timeStr: '', dt: null };
      const local = new Date(stdDt.getTime() + 7 * 3600 * 1000);
      return { date: local, timeStr: formatTime(local), dt: local };
    }
    function departureClock(f) {
      if (!f.localDeparture) return toLocal(f.stdDt);
      return {date:f.localDeparture,dt:f.localDeparture,timeStr:formatTime(f.localDeparture)};
    }
    function parseCrewlist(input) {
      const {rows,offsets,removed}=prepareCrewTimes(input);
      const parsed=[];
      let current = null;
      let headerRowIdx = -1;
      let colIdx = { date: -1, flt: -1, type: -1, reg: -1, dep: -1, arr: -1, std: -1, sta: -1, crew: -1 };
      const norm = (v) => String(v ?? '').trim().toUpperCase();
      for (let i = 0; i < Math.min(10, rows.length); i++) {
        const r = rows[i] || [];
        const hasDate = r.some(c => norm(c) === 'DATE');
        const hasFlt = r.some(c => norm(c) === 'FLT');
        if (hasDate && hasFlt) {
          headerRowIdx = i;
          r.forEach((cell, ci) => {
            const c = norm(cell);
            if (c === 'DATE') colIdx.date = ci;
            else if (c === 'FLT') colIdx.flt = ci;
            else if (c === 'TYPE') colIdx.type = ci;
            else if (c === 'REG') colIdx.reg = ci;
            else if (c === 'DEP') colIdx.dep = ci;
            else if (c === 'ARR') colIdx.arr = ci;
            else if (c === 'STD') colIdx.std = ci;
            else if (c === 'STA') colIdx.sta = ci;
            else if (c === 'CREW') colIdx.crew = ci; // chú ý: khác cột "Crew #"
          });
          break;
        }
      }
      if (headerRowIdx<0 || [colIdx.date,colIdx.flt,colIdx.dep,colIdx.arr,colIdx.std].includes(-1))
        throw Error('Thiếu cột DATE, FLT, DEP, ARR hoặc STD');
      let startRow = headerRowIdx + 1;
      const subRow = rows[startRow] || [];
      if (subRow.some(c => String(c ?? '').toLowerCase().trim() === 'name')) startRow++;
      for (let i = startRow; i < rows.length; i++) {
        const row = rows[i];
        if (!row || !row.length) continue;
        const flt = row[colIdx.flt];
        const typ = colIdx.type >= 0 ? row[colIdx.type] : '';
        const reg = colIdx.reg >= 0 ? row[colIdx.reg] : '';
        const dep = row[colIdx.dep], arr = row[colIdx.arr];
        const std = row[colIdx.std], sta = colIdx.sta >= 0 ? row[colIdx.sta] : null;
        const crew = colIdx.crew >= 0 ? row[colIdx.crew] : null;
        if (offsets.has(i)) {
          if (current) parsed.push(current);
          current = {
            timing: offsets.get(i),
            date: offsets.get(i).date,
            flt: String(flt).trim(),
            type: typ,
            reg: reg ? String(reg).trim() : '',
            dep: dep ? String(dep).trim().toUpperCase() : '',
            arr: arr ? String(arr).trim().toUpperCase() : '',
            std: parseTime(std),
            sta: parseTime(sta),
            crewLines: crew ? [String(crew)] : [],
            staffIds: new Set(),
            cpPlusId: null,
            cpPlusName: null,
            cmId: null,
            cmName: null,
            foId: null,
            foName: null,
            caId: null,
            caName: null
          };
        } else if (current && crew) {
          current.crewLines.push(String(crew));
        }
      }
      if (current) parsed.push(current);
      const extractNameBeforeRole = (line, roleRegexSrc) => {
        const re = new RegExp('-?\\s*(.+?)\\(\\s*(?:' + roleRegexSrc + ')\\s*[,)]', 'i');
        const m = line.match(re);
        if (!m) return null;
        return m[1].trim().replace(/\s*\d+$/, '').trim();
      };
      for (const f of parsed) {
        for (const line of f.crewLines) {
          if (!line) continue;
          const matches = [...line.matchAll(/\(([^)]+)\)\s*(\d+)/g)];
          for (const m of matches) {
            f.staffIds.add(m[2]);
            const roleNorm = m[1].replace(/\s+/g, '').toUpperCase();
            const isDeadhead = roleNorm.includes('DHC');
            if (!f.crewMembers) f.crewMembers = [];
            let memberName = null;
            try {
              const nameRe = new RegExp('-?\\s*(.+?)\\(\\s*' + m[1].replace(/[.*+?^${}()|[\]\\]/g, '\\$&') + '\\s*[,)]', 'i');
              const nm = line.match(nameRe);
              if (nm) memberName = nm[1].trim().replace(/\s*\d+$/, '').trim();
            } catch (e) {}
            const roleBase = roleNorm.split(',')[0].replace(/DHC/g, '').trim();
            f.crewMembers.push({
              role: roleNorm,
              roleBase: roleBase || roleNorm,
              id: m[2],
              name: memberName || '',
              dhc: isDeadhead
            });
            const isCpPlus = roleNorm.includes('CP+') || roleNorm.includes('CPT+') || roleNorm === 'CP';
            const isCm = roleNorm === 'CM' || roleNorm.startsWith('CM,');
            const isFo = roleNorm === 'FO' || roleNorm.startsWith('FO,');
            const isCa = roleNorm === 'CA' || roleNorm.startsWith('CA,');
            const isBm = roleNorm === 'BM' || roleNorm.startsWith('BM,') || roleNorm.includes('BM');
            if (isCpPlus && !isDeadhead) {
              f.cpPlusId = m[2];
              const nm = extractNameBeforeRole(line, 'C\\s*P\\s*T?\\s*\\+?');
              if (nm) f.cpPlusName = nm;
            }
            if (isCm && !isDeadhead) {
              f.cmId = m[2];
              const nm = extractNameBeforeRole(line, 'C\\s*M');
              if (nm) f.cmName = nm;
            }
            if (isFo && !isDeadhead) {
              f.foId = m[2];
              const nm = extractNameBeforeRole(line, 'F\\s*O');
              if (nm) f.foName = nm;
            }
            if (isCa && !isDeadhead) {
              f.caId = m[2];
              const nm = extractNameBeforeRole(line, 'C\\s*A');
              if (nm) f.caName = nm;
            }
            if (isBm && !isDeadhead) {
              f.bmId = m[2];
              const nm = extractNameBeforeRole(line, 'B\\s*M');
              if (nm) f.bmName = nm;
            }
          }
        }
        const t=f.timing;
        const midnight=isValidDate(f.date)?f.date.getTime():NaN;
        const timeMs=d=>isValidDate(d)?((d.getHours()*60+d.getMinutes())*60+d.getSeconds())*1000:NaN;
        const day=86400000;
        const utcClock=(timeMs(f.std)-t.dep*60000+day)%day;
        const start=midnight+(t.localDate ? (utcClock+t.dep*60000)%day-t.dep*60000 : utcClock);
        f.stdDt=Number.isFinite(start)?new Date(start):null;
        if (f.stdDt) {
          if (t.localStd) f.localDeparture=new Date(start+t.dep*60000);
          f.date=new Date(f.stdDt.getFullYear(),f.stdDt.getMonth(),f.stdDt.getDate());
        }
        const duration=(timeMs(f.sta)-t.arr*60000-utcClock+2*day)%day;
        f.staDt=f.stdDt && Number.isFinite(duration)?new Date(start+duration):null;
      }
      if (!parsed.length) throw Error('Không có chuyến bay trong CREWLIST');
      rawFlights=parsed;
      return removed;
    }
    function relevantRoleBases(mode) {
      if (mode === 'CM') return new Set(['CM', 'CA', 'BA', 'BM']);
      return new Set(['CP+', 'CP', 'CPT', 'CPT+', 'FO']);
    }
    function memberRoleMatches(member, mode) {
      const bases = relevantRoleBases(mode);
      const rb = String(member.roleBase || member.role || '').replace(/\s+/g, '').toUpperCase();
      if (bases.has(rb)) return true;
      if (mode !== 'CM' && (rb.indexOf('CP') === 0 || rb === 'FO')) return true;
      return false;
    }
    /** Lấy danh sách thành viên liên quan trên chuyến (CM: CM/CA/BA/BM · CP: CP+/FO) — gồm DHC */
    function getRelevantMembers(f, mode) {
      const list = (f && f.crewMembers) ? f.crewMembers : [];
      const out = [];
      const seen = new Set();
      list.forEach(c => {
        if (!memberRoleMatches(c, mode)) return;
        const key = String(c.id || '') + '|' + String(c.roleBase || '');
        if (seen.has(key)) return;
        seen.add(key);
        out.push(c);
      });
      if (!out.length) {
        if (mode === 'CM') {
          if (f.cmId) out.push({ id: f.cmId, name: f.cmName || '', roleBase: 'CM', dhc: false });
          if (f.caId) out.push({ id: f.caId, name: f.caName || '', roleBase: 'CA', dhc: false });
          if (f.bmId) out.push({ id: f.bmId, name: f.bmName || '', roleBase: 'BM', dhc: false });
        } else {
          if (f.cpPlusId) out.push({ id: f.cpPlusId, name: f.cpPlusName || '', roleBase: 'CP+', dhc: false });
          if (f.foId) out.push({ id: f.foId, name: f.foName || '', roleBase: 'FO', dhc: false });
        }
      }
      return out;
    }
    /** Người đó có đang bắt đầu duty tại chuyến f? (chuyến đầu hoặc rest > 6h) */
    function staffStartsAtFlight(staffId, f, byStaff, REST) {
      if (!staffId || !f) return false;
      const flist = byStaff[String(staffId)] || [];
      let idx = -1;
      for (let i = 0; i < flist.length; i++) {
        if (flist[i].flt === f.flt && flist[i].stdDt && f.stdDt &&
            flist[i].stdDt.getTime() === f.stdDt.getTime()) { idx = i; break; }
      }
      if (idx === -1) idx = flist.findIndex(ff => ff.flt === f.flt);
      if (idx === -1) return false;
      if (idx === 0) return true;
      const prev = flist[idx - 1];
      if (prev.staDt && f.stdDt) return (f.stdDt - prev.staDt > REST);
      return true;
    }
    /** Tính các chuỗi duty bắt đầu từ PQC (CP+/FO hoặc CM) — hàm THUẦN, không đụng DOM/lastResults.
     * Dùng lại nguyên logic của processData() để trang theo dõi Brief luôn ra đúng kết quả
     * như bảng Lọc chuyến bay, mà không phụ thuộc trạng thái tìm kiếm hiện tại trên trang đó. */
    function computeDutyChains(mode, station) {
      mode = mode || 'CP';
      station = station || 'PQC'; // trang Theo dõi Brief gọi không tham số → luôn PQC
      const idField = mode === 'CM' ? 'cmId' : 'cpPlusId';
      const nameField = mode === 'CM' ? 'cmName' : 'cpPlusName';
      const roleLabel = mode === 'CM' ? 'CM/CA/BA' : 'CP+/FO';
      const restH = 6;
      const REST = restH * 3600 * 1000;
      const byStaff = {};
      for (const f of rawFlights) {
        for (const sid of f.staffIds) {
          if (!byStaff[sid]) byStaff[sid] = [];
          byStaff[sid].push(f);
        }
      }
      for (const sid of Object.keys(byStaff)) {
        byStaff[sid].sort((a, b) => (a.stdDt || 0) - (b.stdDt || 0));
      }
      const results = [];
      let pqcTotal = 0, excluded = 0;
      const pqcFlights = rawFlights.filter(f => f.dep === station && getRelevantMembers(f, mode).length);
      const depPqcCount = rawFlights.filter(f => f.dep === station).length;
      const roleCount = pqcFlights.length;
      const uniqueDeps = [...new Set(rawFlights.map(f => f.dep))];
      const seenFltKey = new Set();
      const fltKeyOf = (ff) => String(ff.flt) + '|' + (ff.stdDt ? ff.stdDt.getTime() : '');
      pqcFlights.sort((a, b) => (a.stdDt || 0) - (b.stdDt || 0));
      for (const f of pqcFlights) {
        pqcTotal++;
        const rel = getRelevantMembers(f, mode);
        if (!rel.length) continue;
        const operating = rel.filter(m => !m.dhc);
        if (!operating.length) { excluded++; continue; }
        const starters = operating.filter(m => staffStartsAtFlight(m.id, f, byStaff, REST));
        if (!starters.length) { excluded++; continue; }
        const fltKey = fltKeyOf(f);
        if (seenFltKey.has(fltKey)) continue;
        const primaryPref = mode === 'CM'
          ? (operating.find(m => m.roleBase === 'CM') || starters.find(m => m.roleBase === 'CM') || starters[0])
          : (operating.find(m => m.roleBase === 'CP+' || m.roleBase === 'CP') || starters.find(m => m.roleBase === 'CP+' || m.roleBase === 'CP') || starters[0]);
        const cid = primaryPref ? primaryPref.id : (f[idField] || starters[0].id);
        const cname = primaryPref ? (primaryPref.name || primaryPref.id) : (f[nameField] || cid);
        const flist = byStaff[String(cid)] || [];
        let idx = -1;
        for (let i = 0; i < flist.length; i++) {
          if (flist[i].flt === f.flt && flist[i].stdDt && f.stdDt &&
              flist[i].stdDt.getTime() === f.stdDt.getTime()) { idx = i; break; }
        }
        if (idx === -1) idx = flist.findIndex(ff => ff.flt === f.flt);
        if (idx === -1) idx = 0;
        const seq = [f];
        const legStarters = [starters];
        if (flist.length && idx >= 0) {
          let j = idx + 1;
          while (j < flist.length) {
            const curr = flist[j], prevf = flist[j - 1];
            if (prevf.staDt && curr.stdDt && (curr.stdDt - prevf.staDt > REST)) break;
            const leadMember = getRelevantMembers(curr, mode).find(m => String(m.id) === String(cid));
            if (leadMember && leadMember.dhc) break;
            seq.push(curr);
            const currRel = getRelevantMembers(curr, mode).filter(m => !m.dhc);
            const currStarters = currRel.filter(m => staffStartsAtFlight(m.id, curr, byStaff, REST));
            legStarters.push(currStarters);
            j++;
          }
        }
        for (const sf of seq) seenFltKey.add(fltKeyOf(sf));
        results.push({
          cp: cname,
          cpId: cid,
          seq,
          legStarters,
          briefMembers: starters.map(m => ({
            id: m.id,
            name: m.name || '',
            roleBase: m.roleBase || '',
            dhc: !!m.dhc
          }))
        });
      }
      results.sort((a, b) => (a.seq[0].stdDt || 0) - (b.seq[0].stdDt || 0));
      return { results, roleLabel };
    }
  const callsignOf = flt => {
    const s = String(flt || '').toUpperCase().replace(/[^A-Z0-9]/g, '');
    const num = s.replace(/^(SPQ|9G)(?=\d)/, '');
    return { callsign: 'SPQ' + num, number: num };
  };
  const airports = {
    BKK: [13.6811,100.747002],
    BMV: [12.668299675,108.120002747],
    CAH: [9.177667,105.177778],
    CGK: [-6.12557,106.655998],
    CXR: [11.9982,109.219002],
    DAD: [16.0439,108.198997],
    DIN: [21.3974990845,103.008003235],
    DLI: [11.750556,108.366997],
    DMK: [13.9126,100.607002],
    HAN: [21.221201,105.806999],
    HKG: [22.31184,113.914862],
    HPH: [20.817428,106.724315],
    HUI: [16.400581,107.704094],
    ICN: [37.469101,126.450996],
    KIX: [34.427299,135.244003],
    KUL: [2.74558,101.709999],
    NRT: [35.76858,140.388714],
    PQC: [10.169783,103.99353],
    PXU: [14.004500389099121,108.01699829101562],
    SGN: [10.8188,106.652],
    SIN: [1.35019,103.994003],
    TBB: [13.0496,109.334],
    THD: [19.901667,105.467778],
    TPE: [25.0777,121.233002],
    UIH: [13.955,109.042],
    VCA: [10.083397,105.709371],
    VCL: [15.4033,108.706001],
    VDH: [17.515,106.590556],
    VDO: [21.120693,107.41539],
    VII: [18.7376003265,105.67099762],
    VKG: [9.95802997234,105.132379532]
  };
  const normalize = s => String(s || '').toUpperCase().replace(/[^A-Z0-9]/g,'');
  const tailId = s => {
    const id=normalize(s);
    return /^A[0-9]{3}$/.test(id) ? 'VN'+id : id;
  };
  const registration = tr => {
    const s = tr.dataset.reg || '';
    if (/^VNA[0-9]{3}$/.test(tailId(s))) return 'VN-'+tailId(s).slice(2);
    return /^(?=.{4,10}$)[A-Z0-9]{1,3}-?[A-Z0-9]{2,6}$/.test(s) ? s : '';
  };
  const queryOf = tr => registration(tr) ? 'reg/' + registration(tr) : callsignOf(tr.dataset.flt).callsign;
  const distance = (ac, code) => {
    const point = airports[code];
    if (!point || !Number.isFinite(ac.lat) || !Number.isFinite(ac.lon) ||
        Math.abs(ac.lat)>90 || Math.abs(ac.lon)>180) return NaN;
    const [lat,lon] = point;
    return 111.2 * Math.hypot(ac.lat-lat, (ac.lon-lon)*Math.cos(lat*Math.PI/180));
  };
  const current = (rec, now, field) => rec && rec.ac && Number.isFinite(rec.ac[field]) &&
    rec.ac[field]>=0 && now-rec.at+rec.delay+rec.ac[field]*1000 <= 150000;
  const utc = d => d && Date.UTC(d.getFullYear(),d.getMonth(),d.getDate(),d.getHours(),d.getMinutes());
  const legKey = (tail,time,flt) => [normalize(tail),time,callsignOf(flt).number].join('|');
  let source, inbound = new Map();
  function previousLeg(tr) {
    const tail=registration(tr);
    if (!tail || typeof rawFlights==='undefined') return null;
    if (source!==rawFlights) {
      source=rawFlights;
      inbound.clear();
      const rotations=new Map();
      for (const f of source) {
        const reg=tailId(f.reg), start=utc(f.stdDt);
        if (!reg || !start) continue;
        if (!rotations.has(reg)) rotations.set(reg,new Map());
        const legs=rotations.get(reg), key=legKey(reg,start,f.flt);
        legs.set(key,{key,start,end:utc(f.staDt),number:callsignOf(f.flt).number,
          from:normalize(f.dep),to:normalize(f.arr)});
      }
      for (const legs of rotations.values()) {
        const list=[...legs.values()].sort((a,b)=>a.start-b.start);
        for (let i=1;i<list.length;i++) {
          const p=list[i-1], next=list[i];
          if (p.start===list[i-2]?.start || p.start===next.start || next.start===list[i+1]?.start) continue;
          if (p.to!==next.from || !/^[A-Z]{3}$/.test(p.to) || !p.number || !p.from) continue;
          if (p.end>next.start || next.start-(p.end||p.start)>18*60*MIN) continue;
          inbound.set(next.key,p);
        }
      }
    }
    return inbound.get(legKey(tail,Number(tr.dataset.utc),tr.dataset.flt));
  }
  function scheduledPosition(prior,now) {
    let leg=prior;
    while (leg && now<leg.start) leg=inbound.get(leg.key);
    if (!leg) return prior.from+' → '+prior.to;
    if (leg.end && now>=leg.end) return 'Ở '+leg.to;
    return (leg===prior?'':leg.number+' · ')+leg.from+' → '+leg.to;
  }
  function rotationTitle(prior) {
    const route=[];
    for (let leg=prior;leg && route.length<5;leg=inbound.get(leg.key))
      route.unshift(leg.number+' '+leg.from+' → '+leg.to);
    return 'CREWLIST · '+route.join(' / ');
  }
  const trackingStart = (tr,dep,prior) => prior ? prior.start-180*MIN :
    dep-(registration(tr)?12:3)*60*MIN;
  function statusOf(tr, now) {
    const dep = Number(tr.dataset.utc);
    const sta = Number(tr.dataset.sta);
    const arr = sta || dep + 120*MIN;
    const depCode = tr.dataset.dep, arrCode = tr.dataset.arr;
    const rec = liveState.get(queryOf(tr));
    const ac = current(rec,now,'seen') ? rec.ac : null;
    const reg = registration(tr);
    const prior=previousLeg(tr);
    const tracking=now>=trackingStart(tr,dep,prior);
    const linked=prior && now<arr && tracking;
    const prep = tracking && now < dep;
    const unknown = {cls:'idle',text:'Chưa rõ vị trí',detail:'Trước STD',title:'Chưa xác nhận được vị trí tàu tại sân bay đi'};
    if (!dep) return {cls:'idle',text:'Không rõ giờ'};
    const waiting = (position='',tracked='') => ({
      target:tracked || prior.number,live:!!tracked,
      cls:'wait',waiting:true,text:'Chờ tàu từ '+prior.number,
      detail:position || scheduledPosition(prior,now)+' · theo lịch',
      estimate:!position,title:rotationTitle(prior)+(position?' · ADS-B: '+position:' · Chưa xác nhận vị trí bằng ADS-B')
    });
    if (ac && tracking && now<=arr+180*MIN) {
      const ground = ac.alt_baro==='ground';
      const airborne = Number.isFinite(ac.alt_baro);
      const flight = normalize(ac.flight);
      const same = flight===callsignOf(tr.dataset.flt).callsign;
      const freshPos = current(rec,now,'seen_pos');
      const km = freshPos ? distance(ac,depCode) : NaN;
      const info = 'ADS-B · '+normalize(ac.r)+' · '+(flight||'chưa có số hiệu');
      if (same && airborne && now>=dep-45*MIN)
        return {cls:'air',text:'Đang bay',live:true,title:info+' · '+ac.alt_baro+' ft'};
      if (same && ground && now>=dep && freshPos && distance(ac,arrCode)<=5)
        return {cls:'done',text:'Đã đáp',landed:true,title:info+' · Trên mặt đất gần sân bay đến'};
      if (linked && ground && km<=5 && (now>=prior.start || flight==='SPQ'+prior.number)) {
        const matched=flight==='SPQ'+prior.number;
        return {cls:'ready',text:matched?'Tàu đã đáp tại '+depCode:'Tàu đã ở '+depCode,
          detail:'Từ chuyến '+prior.number+(matched?'':' · theo lịch'),
          title:info+' · Tàu ở sân bay đi. Chuyến '+normalize(tr.dataset.flt)+' chưa được tính là đã đáp.'};
      }
      if (linked && !same && ground && freshPos && km>5) {
        const airport=Object.keys(airports).find(code=>distance(ac,code)<=5);
        return waiting(airport ? 'Đang ở '+airport : 'Cách '+depCode+' '+Math.round(km)+' km');
      }
      if (linked && airborne && flight && !same) {
        if (flight==='SPQ'+prior.number)
          return waiting(km<=5?'Đang gần '+depCode:'Đang bay đến '+depCode,prior.number);
        return waiting('Đang bay · '+flight,/^SPQ[0-9]+$/.test(flight)?flight.slice(3):'');
      }
      if (linked && now<prior.start) return waiting();
      if (!prior && prep && reg && airborne && !same && /^SPQ[0-9]+$/.test(flight))
        return {cls:'wait',waiting:true,text:'Tàu đang bay · '+flight.slice(3),detail:'Chưa rõ điểm đến',
          target:flight.slice(3),live:true,title:info+' · Không có chặng nối trong CREWLIST'};
      if (ground && km<=5 && now<arr)
        return {cls:'ready',text:'Đã ở '+depCode,detail:'Trên mặt đất',title:info+' · Trong bán kính 5 km, chưa xác nhận sẵn sàng khai thác'};
      if (reg && (prep || (now>=dep && now<arr && flight && !same && distance(ac,arrCode)>5)) && km>5 && (ground || (airborne && flight && !same)))
        return {cls:'wait',waiting:true,text:'Chờ tàu về',detail:depCode+' · '+Math.round(km)+' km',title:info+' · Cách sân bay đi '+Math.round(km)+' km. Chưa xác nhận điểm đến của chặng trước.'};
      if (reg && (prep || (now>=dep && now<arr)) && airborne && flight && !same && km<=5)
        return {cls:'wait',waiting:true,text:'Chờ tàu đáp',detail:depCode+' · gần sân',title:info+' · Chưa có tín hiệu trên mặt đất'};
      if (now>=dep && ground && same)
        return {cls:'idle',text:'Dưới đất',title:info+' · Chưa xác nhận sân bay'};
    }
    if (prior && now<dep) {
      if (!prior.end || now<prior.end) return waiting();
      return {cls:'ready',text:'Tàu tại '+depCode,detail:'Từ '+prior.number+' · theo lịch',
        estimate:true,title:'Ước tính theo STA chuyến '+prior.number+' · Chưa xác nhận vị trí tàu'};
    }
    if (prep) return unknown;
    if (now<dep) return {cls:'idle',text:'Chưa đến STD',title:'Chưa xác nhận được vị trí tàu'};
    const title='Ước tính theo crewlist, chưa xác nhận bằng ADS-B'+(sta?'':' · tạm tính 2 giờ bay');
    return now<arr+15*MIN ? {cls:'air',text:'Đang bay',estimate:true,title}
      : {cls:'done',text:'Đã đáp',landed:true,estimate:true,title};
  }
function buildDaysForMonth(year,month){
  const days=[]; const prev=month===1?{y:year-1,m:12}:{y:year,m:month-1};
  for(let d=26;d<=31;d++){ const dt=new Date(prev.y,prev.m-1,d); if(dt.getMonth()!==prev.m-1) break; days.push([d,['CN','T2','T3','T4','T5','T6','T7'][dt.getDay()],prev.m,prev.y]); }
  for(let d=1;d<=25;d++){ const dt=new Date(year,month-1,d); days.push([d,['CN','T2','T3','T4','T5','T6','T7'][dt.getDay()],month,year]); }
  return days;
}
function parseRosterWorkbook(wb,year,month){
  const ws=wb.Sheets[wb.SheetNames[0]];
  const rows=XLSX.utils.sheet_to_json(ws,{header:1,defval:'',raw:true});
  if(!rows.length) throw new Error('File trống');
  /** Nhận diện ô tiêu đề cột ngày: 26 | 26/09 | Date | serial Excel */
  function isDayHeaderCell(v){
    if(v==null || v==='') return false;
    if(v instanceof Date && !isNaN(v.getTime())) return true;
    if(typeof v==='number' && v>0){
      if(v>=1 && v<=31) return true;
      if(v>=30000 && v<=60000) return true;
      return false;
    }
    const s=String(v).trim();
    if(/^\d{1,2}$/.test(s)) return true;                     // "26"
    if(/^\d{1,2}[\/\-.]\d{1,2}([\/\-.]\d{2,4})?$/.test(s)) return true; // "26/09" "26-09-2026"
    if(/^\d{1,2}\s*\/\s*\d{1,2}$/.test(s)) return true;
    return false;
  }
  /** Ô tiêu đề → {d,m,y} (m,y = null nếu ô chỉ ghi số ngày) */
  function headerDateInfo(v){
    if(v instanceof Date && !isNaN(v.getTime())){
      if(v.getUTCHours()===0&&v.getUTCMinutes()===0&&v.getUTCSeconds()===0)
        return {d:v.getUTCDate(), m:v.getUTCMonth()+1, y:v.getUTCFullYear()};
      const t=new Date(v.getTime()+12*3600*1000);
      return {d:t.getDate(), m:t.getMonth()+1, y:t.getFullYear()};
    }
    if(typeof v==='number'){
      if(v>=1 && v<=31) return {d:Math.floor(v), m:null, y:null};
      const t=new Date((Math.floor(v)-25569)*86400*1000);
      return {d:t.getUTCDate(), m:t.getUTCMonth()+1, y:t.getUTCFullYear()};
    }
    const s=String(v==null?'':v).trim();
    let mt=s.match(/^(\d{1,2})\s*[\/\-.]\s*(\d{1,2})(?:\s*[\/\-.]\s*(\d{2,4}))?$/);
    if(mt){ let y=mt[3]?+mt[3]:null; if(y!=null&&y<100) y+=2000; return {d:+mt[1], m:+mt[2], y}; }
    mt=s.match(/^(\d{1,2})$/);
    return mt ? {d:+mt[1], m:null, y:null} : {d:0, m:null, y:null};
  }
  function dayNumFromHeader(v){ return headerDateInfo(v).d; }
  let headerRow=-1;
  for(let i=0;i<Math.min(30,rows.length);i++){
    const r=rows[i];
    const labels=r.map(c=>String(c==null?'':c).trim());
    const hasName=labels.some(x=>/họ\s*tên|ho\s*ten/i.test(x));
    const hasMa=labels.some(x=>/mã|ma\s*nv|nhân\s*viên/i.test(x));
    const dayHits=r.filter(isDayHeaderCell).length;
    if(hasName && (dayHits>=3 || hasMa)){ headerRow=i; break; }
  }
  if(headerRow<0) throw new Error('Không tìm thấy dòng tiêu đề Họ tên / ngày. Hãy dùng nút «Mẫu Excel» để tải file đúng định dạng.');
  const headerRaw=rows[headerRow];
  const header=headerRaw.map(c=>String(c==null?'':c).trim());
  let nameCol=header.findIndex(h=>/họ\s*tên|ho\s*ten/i.test(h));
  let idCol=header.findIndex(h=>/mã|ma\s*nv/i.test(h));
  let posCol=header.findIndex(h=>/vị\s*trí|vi\s*tri/i.test(h));
  if(nameCol<0) nameCol=2; if(idCol<0) idCol=1; if(posCol<0) posCol=0;
  const dayCols=[];
  let start=nameCol+1;
  for(let c=start;c<headerRaw.length;c++){
    if(isDayHeaderCell(headerRaw[c])) dayCols.push(c);
    else if(dayCols.length) break; // đã bắt đầu dải ngày → dừng khi hết
  }
  if(dayCols.length<7){
    dayCols.length=0;
    for(let c=0;c<headerRaw.length;c++){
      if(isDayHeaderCell(headerRaw[c])) dayCols.push(c);
    }
  }
  if(dayCols.length<7) throw new Error('Không đủ cột ngày (cần ≥7, hiện '+dayCols.length+'). Hãy dùng nút «Mẫu Excel» (không đổi dòng tiêu đề cột ngày).');
  const infos=dayCols.map(c=>headerDateInfo(headerRaw[c])).filter(x=>x.d>0&&x.m!=null);
  if(infos.length){
    const e25=infos.find(x=>x.d===25);
    let em, ey;
    if(e25){ em=e25.m; ey=e25.y; }
    else{
      const last=infos[infos.length-1];
      em=last.d<=25?last.m:(last.m===12?1:last.m+1);
      ey=last.y!=null?(last.d<=25?last.y:(last.m===12?last.y+1:last.y)):null;
    }
    month=em; if(ey!=null) year=ey;
  } else {
    for(let i=0;i<headerRow;i++){
      const line=rows[i].map(c=>String(c||'')).join(' ');
      const m=line.match(/Tháng\s*(\d{1,2})\s*\/\s*(\d{4})/i);
      if(m){ month=+m[1]; year=+m[2]; }
    }
  }
  DAYS=buildDaysForMonth(year,month);
  const dayIdxByNum = new Map();
  DAYS.forEach((dd,i)=> dayIdxByNum.set(dd[0], i));
  const colDayIdx = dayCols.map(c=>{
    const d=dayNumFromHeader(headerRaw[c]);
    return dayIdxByNum.has(d) ? dayIdxByNum.get(d) : -1;
  });
  const list=[]; let currentDept='DM';
  const SHIFT_ONLY=/^(HC|M|E|C9|NL|P|SN|T|B|HC\+C9|OFF|NC|HS|HT|SS|ST|PS|PT|PN|PS1|PT1)$/i;
  const STOP_SECTION=/check\s*cơ\s*cấu|total\s*hdq|^ca\s*sáng|^ca\s*tối|^hành\s*chính|train+ing|^off$/i;
  for(let i=headerRow+1;i<rows.length;i++){
    const r=rows[i]; if(!r||!r.length) continue;
    const pos=String(r[posCol]||'').trim();
    const idRaw=String(r[idCol]||'').replace(/\s+/g,'').trim();
    const name=String(r[nameCol]||'').trim();
    if(STOP_SECTION.test(pos)||STOP_SECTION.test(name)||STOP_SECTION.test(idRaw)) break;
    if(pos){
      const mapped = ensureDept(pos);
      if(mapped) currentDept = mapped;
      if(!name || name.toLowerCase()===pos.toLowerCase()) continue;
    } else if(!idRaw && name && name.length>=2 && name.length<=40){
      const hasAnyShift = dayCols.some(c => normalizeShift(r[c]));
      if(!hasAnyShift && !/phạm|nguyễn|trần|lê|phan|huỳnh|võ|đặng|bùi|đỗ|hồ|ngô|dương|lý/i.test(name)){
        const mapped = ensureDept(name);
        if(mapped){ currentDept = mapped; continue; }
      }
    }
    if(!name) continue;
    if(SHIFT_ONLY.test(name)) continue;
    if(/^từ\s/i.test(name)) continue;
    if(/total|tổng|check/i.test(name)) continue;
    if(/nhân viên|tổng ca/i.test(name)) continue;
    const idOk = !idRaw || /^0*\d{3,10}$/.test(idRaw);
    if(!idOk) continue;
    if(!name || name.length<2) continue;
    let shifts = new Array(DAYS.length).fill('');
    dayCols.forEach((c, ci)=>{
      const idx = colDayIdx[ci];
      if(idx >= 0) shifts[idx] = normalizeShift(r[c]);
    });
    list.push({
      id:idRaw.replace(/^0+/,'')||idRaw,
      name, dept: currentDept || 'DM', shifts,
      key:list.length
    });
  }
  if(!list.length) throw new Error('Không đọc được nhân viên nào');
  return {year,month,employees:list,dates:DAYS.map(([d,_,m,y])=>[y,m,d].map(x=>String(x).padStart(2,'0')).join('-'))};
}
const ensureDept=s=>String(s).trim();
const normalizeShift=v=>String(v??'').trim().toUpperCase();
