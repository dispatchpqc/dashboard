// Public bridge. All inputs are data, never executable code.
function workbook(data) {
  const wb=XLSX.read(data,{type:'base64',cellDates:true,cellHTML:false});
  const sheet=wb.Sheets[wb.SheetNames[0]];
  if (!sheet?.['!ref']) throw Error('Không có bảng dữ liệu.');
  const end=XLSX.utils.decode_range(sheet['!ref']).e;
  if(end.r>30000 || end.c>160) throw Error('Bảng quá lớn.');
  return wb;
}
function loadRoster(data,year,month) {
  return JSON.stringify(parseRosterWorkbook(workbook(data),year,month));
}
function loadCrew(data) {
  const previous=rawFlights;
  try {
    const wb=workbook(data);
    const rows=XLSX.utils.sheet_to_json(wb.Sheets[wb.SheetNames[0]],{header:1,raw:true,defval:null});
    const removed=parseCrewlist(rows);
    rawFlights=rawFlights.filter(f=>f.stdDt && f.flt && f.dep && f.arr);
    if(!rawFlights.some(f=>f.crewMembers?.length)) throw Error('Không đọc được tổ bay. Kiểm tra cột Crew.');
    liveState.clear();
    return JSON.stringify({count:rawFlights.length,removed,stations:[...new Set(rawFlights.map(f=>f.dep))].sort()});
  } catch(e) {rawFlights=previous;throw e}
}
function demoCrew(now) {
  const wb=XLSX.utils.book_new();
  const rows=[['DATE','FLT','REG','DEP','ARR','STD','STA','CREW']];
  for(const [n,reg,dep,arr,delta,duration,id] of [
    ['511','VN-A286','TPE','PQC',-115,165,1],['450','VN-A286','PQC','ICN',136,310,2],
    ['1244','VN-A281','PQC','HAN',212,125,3],['708','VN-A281','BKK','PQC',70,75,4],
    ['225','VN-A970','PQC','DAD',300,95,5],['226','VN-A970','DAD','PQC',435,95,5],
    ['709','VN-A281','PQC','BKK',-120,75,4]]) {
    const when=new Date(now+delta*MIN);
    rows.push([when.toISOString().slice(0,10),n,reg,dep,arr,when.toISOString().slice(11,16),new Date(+when+duration*MIN).toISOString().slice(11,16),'DEMO (CP+) '+(1000+id)]);
    rows.push([null,null,null,null,null,null,null,'DEMO (CM) '+(2000+id)]);
  }
  XLSX.utils.book_append_sheet(wb,XLSX.utils.aoa_to_sheet(rows),'Flights');
  return loadCrew(XLSX.write(wb,{type:'base64',bookType:'xlsx'}));
}
function signal(query,body,now) {
  const data=JSON.parse(body);
  const found=(data.ac||[]).filter(a=>query.startsWith('reg/')?normalize(a.r)===normalize(query.slice(4)):normalize(a.flight)===query);
  const stamp=data.now>1e12?data.now:data.now*1000;
  const delay=Number.isFinite(stamp)?Math.abs(now-stamp):0;
  liveState.set(query,{ac:found.length===1?found[0]:null,at:now,delay});
  return 'true';
}
function flightsJSON(mode,station,now) {
  if(!rawFlights.length)return '[]';
  const legs=new Map();
  const groups=mode==='ALL'?[{seq:rawFlights}]:computeDutyChains(mode,station).results;
  for(const g of groups) for(const [idx,f] of g.seq.entries()){
    const start=utc(f.stdDt), end=utc(f.staDt)||start+120*MIN;
    const tr={dataset:{utc:start,sta:end,reg:f.reg.toUpperCase(),dep:f.dep,arr:f.arr,flt:f.flt}};
    const key=legKey(f.reg,start,f.flt);
    const st=statusOf(tr,now);
    const prev=previousLeg(tr), query=queryOf(tr);
    const route=[];
    for(let leg=prev;leg && route.length<6;leg=inbound.get(leg.key)){
      route.unshift({number:leg.number,from:leg.from,to:leg.to,start:leg.start});
    }
    const crew=(mode==='ALL'?(f.crewMembers||[]):getRelevantMembers(f,mode)).map(m=>[m.roleBase,m.name,m.id].join('  '));
    const brief=idx===0 && mode!=='ALL'?start-brfOffsetMinFor(f.arr)*MIN:null;
    if(legs.has(key)&&!brief)continue;
    legs.set(key,{id:key,number:callsignOf(f.flt).number,reg:f.reg,from:f.dep,to:f.arr,start,end,brief,crew,route,
      status:st.text,kind:st.cls,detail:st.detail||(st.estimate?'Theo lịch':st.live||st.landed?'ADS-B':'Chưa xác nhận'),
      estimate:!!st.estimate,waiting:!!st.waiting,query,target:st.target||callsignOf(f.flt).number,live:!!st.live,
      eligible:now>=trackingStart(tr,start,prev)&&now<=end+180*MIN,checked:liveState.get(query)?.at||null});
  }
  return JSON.stringify([...legs.values()].sort((a,b)=>a.start-b.start));
}
