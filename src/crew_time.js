// Convert the selected local clock to the UTC wall-clock representation used by
// WorkHub. Never edit the workbook on disk or persist a second copy of the crew.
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
  // Local clocks on the covered routes are east of UTC. Check both directions
  // modulo 24 h so a local departure after midnight is still identified.
  const calendar=v=>{
    if (isValidDate(v)) return new Date(v.getFullYear(),v.getMonth(),v.getDate());
    if (typeof v==='number') {
      const d=XLSX.SSF.parse_date_code(v);
      if (d) return new Date(d.y,d.m-1,d.d);
    }
    return parseDate(v);
  };
  function choose(key) {
    const list=cols[key];
    if (list.length<2) return list[0];
    const fail=()=>{throw Error('Không phân biệt được '+key+' Local và Zulu. Kiểm tra tiêu đề cột.');};
    if (list.length!==2) fail();
    const [a,b]=list;
    if (a.kind && a.kind===b.kind) fail();
    if (a.kind || b.kind) return a.kind==='local'||b.kind==='utc' ? a : b;
    let selected;
    for (const r of flights) {
      let diff;
      if (key==='DATE') {
        const x=calendar(r[a.i]), y=calendar(r[b.i]);
        if (!x || !y) continue;
        diff=Math.round((x-y)/86400000);
        if (Math.abs(diff)>1) fail();
      } else {
        const x=mins(r[a.i]), y=mins(r[b.i]);
        if (x==null || y==null) continue;
        diff=(x-y+2160)%1440-720;
        if (diff && (Math.abs(diff)>660 || diff%15)) fail();
      }
      if (!diff) continue;
      const candidate=diff>0?a:b;
      if (selected && candidate!==selected) fail();
      selected=candidate;
    }
    if (selected) return selected;
    if (key==='DATE' && flights.length && flights.every(r=>calendar(r[a.i])?.getTime()===calendar(r[b.i])?.getTime())) return a;
    fail();
  }
  const std=choose('STD'), sta=choose('STA'), date=choose('DATE');
  if (!std || !date || dep<0 || arr<0) throw Error('Thiếu DATE, STD, DEP hoặc ARR');
  const banner=rows.slice(0,h).flat().map(norm).join(' ');
  const localDefault=cols.STD.length===2 || cols.STA.length===2 ||
    /TIMES? IN (LOCAL|LT|LCL)/.test(banner) || std.kind==='local';
  const local=(c,key)=>c && (cols[key].length===2 || (c.kind ? c.kind==='local' : localDefault));
  const localDate=local(date,'DATE');
  const drop=new Set();
  for (const [key,c] of Object.entries({DATE:date,STD:std,STA:sta}))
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
    if (i>h && r[flt]!=null && norm(r[flt]) && !zone(r[flt]) && (r[date.i]!=null || cols.DATE.some(c=>r[c.i]!=null))) {
      if (drop.size && (!calendar(r[date.i]) || mins(r[std.i])==null))
        throw Error('Thiếu DATE hoặc STD Local ở dòng '+(i+1));
      offsets.set(i,{dep:offset(r,std,'STD',norm(r[dep])),arr:offset(r,sta,'STA',norm(r[arr])),
        localDate,localStd:local(std,'STD'),date:localDate?calendar(r[date.i]):parseDate(r[date.i])});
    }
    return keep.map(j=>(i===h?header:r)[j]);
  });
  return {rows:cleaned,offsets,removed:drop.size};
}
