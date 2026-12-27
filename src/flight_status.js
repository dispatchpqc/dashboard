/* WorkHub: cột Trạng thái / OFP / GD cho bảng Lọc chuyến bay.
   Dùng chung biến toàn cục của dsp_asst.html (rawFlights, pibFlights, spFolderPath…). */
(function () {
  'use strict';
  const MIN = 60000;
  const docState = new Map();   // folderPath -> { ofp, gd }
  const liveState = new Map();  // REG hoặc callsign -> { at, delay, ac }
  let filter = 'all';
  let polling = false;
  let checking = false;

  const body = document.getElementById('resultBody');
  const card = document.getElementById('resultCard');
  if (!body || !card) return;

  const bar = document.createElement('div');
  bar.className = 'wh-bar';
  bar.innerHTML =
    '<div class="wh-seg" role="group" aria-label="Lọc theo trạng thái">' +
      '<button type="button" data-f="all" class="on">Tất cả <b></b></button>' +
      '<button type="button" data-f="open">Chưa đáp <b></b></button>' +
      '<button type="button" data-f="waiting">Chờ tàu <b></b></button>' +
      '<button type="button" data-f="landed">Đã đáp <b></b></button>' +
    '</div>' +
    '<span class="wh-note">ADS-B · Chưa kiểm tra</span>' +
    '<button type="button" class="btn wh-check">Kiểm tra OFP &amp; GD</button>';
  card.insertBefore(bar, card.firstChild);

  const note=bar.querySelector('.wh-note');
  note.title='Nguồn adsb.lol · Thời điểm truy vấn gần nhất (giờ Việt Nam). Nhãn theo lịch là ước tính.';
  const vnClock=new Intl.DateTimeFormat('vi-VN',{timeZone:'Asia/Ho_Chi_Minh',hour:'2-digit',minute:'2-digit',second:'2-digit',hourCycle:'h23'});
  const callsignOf = flt => {
    const s = String(flt || '').toUpperCase().replace(/[^A-Z0-9]/g, '');
    const num = s.replace(/^(SPQ|9G)(?=\d)/, '');
    return { callsign: 'SPQ' + num, number: num };
  };
  const rows = () => Array.from(body.querySelectorAll('tr.flight-row'));
  // OurAirports airport reference points (public domain). Proximity is not gate readiness.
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

  // Index the complete crewlist, not the visible crew or station groups.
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

  // Walk back through intervening sectors, including those absent from the view.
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

  // For unlinked overnight departures, look up the tail even without an inbound row.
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

  function docCell(td, value) {
    const state = value === true ? 'yes' : value === false ? 'no' : '';
    if (td.dataset.state === state && td.firstChild) return;
    td.dataset.state = state;
    const label = state === 'yes' ? 'Có' : state === 'no' ? 'Thiếu' : 'Kiểm tra';
    const tip = state === 'yes' ? 'Xem trước, tải hoặc in' : 'Kiểm tra lại trên SharePoint';
    td.innerHTML = '<button type="button" class="wh-doc ' + (state || 'unknown') + '" title="' + tip + '">' + label + '</button>';
  }

  const deck=document.createElement('section');
  deck.className='ops-deck';
  deck.innerHTML=`<div class="ops-main"><div class="ops-eyebrow">ĐIỀU PHỐI BAY</div><strong>Chào ca trực mới</strong><div class="ops-sub">Mở CREWLIST để xem chuyến sắp khởi hành.</div></div>
  <svg viewBox="0 0 240 86" aria-hidden="true"><g fill="none" stroke="#ffffff44"><ellipse cx="122" cy="43" rx="105" ry="37"/><ellipse cx="122" cy="43" rx="62" ry="37"/><path d="M17 43H227M122 6V80"/></g><path d="M16 62Q115 -15 223 34" fill="none" stroke="#ffd180" stroke-width="2" stroke-dasharray="5 5"/><g fill="#fff"><circle cx="16" cy="62" r="4"/><circle cx="223" cy="34" r="4"/></g><path class="ops-plane" transform="translate(122 13) rotate(-6)" fill="#ffcb72" d="M-17 -3L-10 -2L-2 -15L2 -15L0 -2L12 -2Q21 0 12 3L0 3L2 16L-2 16L-10 3L-17 4L-20 8L-22 8L-21 0L-22 -8L-20 -8Z"/></svg>
  <div class="ops-clocks"><div>VIỆT NAM<b></b></div><div>UTC<b></b></div></div>`;
  const page=document.getElementById('page-filter');
  page.prepend(deck);
  const search=document.createElement('input');
  search.type='search';search.className='ops-search';search.placeholder='Tìm chuyến, tàu, sân bay, tổ bay…';search.setAttribute('aria-label',search.placeholder);
  bar.insertBefore(search,note);
  const empty=document.createElement('p');empty.className='ops-empty';empty.hidden=true;empty.textContent='Không có chuyến phù hợp. Thử đổi bộ lọc hoặc xóa từ khóa.';
  bar.after(empty);
  const compact=s=>String(s).normalize('NFD').replace(/[\u0300-\u036f]/g,'').toUpperCase().replace(/Đ/g,'D').replace(/[^A-Z0-9]/g,'');
  let term='',dense=false;
  const density=document.createElement('button');
  density.type='button';density.className='ops-density';density.textContent='Thu gọn';density.setAttribute('aria-pressed','false');
  density.onclick=()=>{dense=!dense;card.classList.toggle('ops-dense',dense);density.textContent=dense?'Mở rộng':'Thu gọn';density.setAttribute('aria-pressed',String(dense))};
  bar.insertBefore(density,note);
  function applyVisibility(){
    let visible=0;
    for(const tr of rows()){
      const hidden=tr._statusHidden || !!(term&&!tr._lookup?.includes(term));
      if(tr.hidden!==!!hidden)tr.hidden=!!hidden;
      if(!hidden)visible++;
    }
    empty.hidden=visible>0;
    for(const head of body.querySelectorAll('tr.group-header')){
      let el=head.nextElementSibling,show=false;
      while(el&&!el.classList.contains('group-header')){
        if(el.classList.contains('flight-row')&&!el.hidden)show=true;
        if(el.classList.contains('sep-row')){el.hidden=!show;break}
        el=el.nextElementSibling;
      }
      head.hidden=!show;
    }
  }
  let inputFrame;
  search.oninput=()=>{term=compact(search.value);cancelAnimationFrame(inputFrame);inputFrame=requestAnimationFrame(applyVisibility)};
  function clocks(){
    if(document.hidden)return;
    const now=new Date();
    const values=[vnClock.format(now).slice(0,5),now.toISOString().slice(11,16)];
    deck.querySelectorAll('b').forEach((el,i)=>{if(el.textContent!==values[i])el.textContent=values[i]});
  }
  clocks();setInterval(clocks,15000);document.addEventListener('visibilitychange',clocks);
  function updateDeck(next,total,landed){
    page.classList.toggle('has-board',!!total);
    const d=next?.dataset;
    const values=d?['STD SẮP TỚI   /   '+d.flt,d.dep+'  →  '+d.arr,[d.reg,vnClock.format(+d.utc).slice(0,5)+' VN',new Date(+d.utc).toISOString().slice(11,16)+' UTC'].filter(Boolean).join('   ·   ')]:
      total?['TỔNG QUAN CA TRỰC',landed+' / '+total+' đã đáp','Không còn STD sắp tới trong bảng.']:['ĐIỀU PHỐI BAY','Chào ca trực mới','Mở CREWLIST để xem chuyến sắp khởi hành.'];
    deck.querySelectorAll('.ops-main > *').forEach((el,i)=>{if(el.textContent!==values[i])el.textContent=values[i]});
  }
  function paint() {
    const now = Date.now();
    let landed = 0, total = 0, waiting = 0, next=null;
    for (const tr of rows()) {
      const st = statusOf(tr, now);
      total++;
      if (st.landed) landed++;
      if (st.waiting) waiting++;
      const td = tr.querySelector('td.c-status');
      if (td) {
        const clickable = !st.landed || st.estimate;
        const detail=st.detail || (st.estimate?(st.landed?'Tại ':'Đến ')+tr.dataset.arr+' · theo lịch':st.live?'Đến '+tr.dataset.arr+' · ADS-B':st.landed?'Tại '+tr.dataset.arr+' · ADS-B':'Chưa xác nhận');
        const cls='wh-status '+st.cls+(st.estimate?' est':'');
        const time=liveState.get(queryOf(tr))?.at;
        const title=(st.title||'')+(time?' · Tra ADS-B lúc '+vnClock.format(time):'')+(clickable?' · Mở Flightradar24':'');
        const signature=[cls,st.text,detail,title,st.target,st.live,clickable].join('|');
        if (td._signature!==signature) {
          let btn=td.querySelector('button.wh-status');
          if (!btn) {
            btn=document.createElement('button');
            btn.type='button';
            btn.innerHTML='<span></span><small></small>';
            td.replaceChildren(btn);
          }
          btn.className=cls;
          btn.disabled=!clickable;
          btn.dataset.target=st.target||'';
          btn.dataset.live=st.live?'1':'0';
          btn.title=title;
          btn.firstElementChild.textContent=st.text;
          btn.lastElementChild.textContent=detail;
          td._signature=signature;
        }
      }
      const doc = docState.get(tr.dataset.folder) || {};
      const o = tr.querySelector('td.c-ofp'), g = tr.querySelector('td.c-gd');
      if (o) docCell(o, doc.ofp);
      if (g) docCell(g, doc.gd);
      const hidden = (filter === 'waiting' && !st.waiting) || (filter === 'open' && st.landed) || (filter === 'landed' && !st.landed);
      tr._statusHidden=hidden;
      const d=tr.dataset;
      if(!st.landed && +d.utc>now && (!next || +d.utc<+next.dataset.utc))next=tr;
      if(!tr._lookup)tr._lookup=compact([d.flt,d.reg,d.dep,d.arr,tr.querySelector('.c-crew')?.textContent].join(' '));
    }
    applyVisibility();
    updateDeck(next,total,landed);
    const counts = { all: total, open: total - landed, waiting, landed };
    bar.querySelectorAll('.wh-seg button').forEach(b => { const count = b.querySelector('b'), value = String(counts[b.dataset.f]); if (count.textContent !== value) count.textContent = value; });
  }

  let retryAfter=0;
  const active = () => !document.hidden && card.getClientRects().length>0;
  async function poll() {
    if (polling || !active() || Date.now()<retryAfter) return;
    polling=true;
    try {
      const now=Date.now(), due=new Set();
      for (const [q,rec] of liveState) if(now-rec.at>6*60*MIN) liveState.delete(q);
      for (const tr of rows()) {
        const dep=Number(tr.dataset.utc), arr=Number(tr.dataset.sta)||dep+120*MIN;
        const q=queryOf(tr), rec=liveState.get(q);
        const prior=previousLeg(tr);
        const from=trackingStart(tr,dep,prior);
        const refresh=!prior && now<dep-180*MIN ? 15*MIN : 2*MIN;
        if (dep && now>=from && now<=arr+180*MIN && (!rec || now-rec.at>=refresh)) due.add(q);
      }
      const queue=Array.from(due).sort((a,b)=>(liveState.get(a)?.at||0)-(liveState.get(b)?.at||0)).slice(0,20);
      for (const q of queue) {
        if (!active()) break;
        try {
          const r=await fetch('/api/live/'+q,{cache:'no-store'});
          if (!r.ok) throw Error('ADS-B unavailable');
          const data=await r.json();
          const matches=(data.ac||[]).filter(a=>q.startsWith('reg/')
            ? normalize(a.r)===normalize(q.slice(4)) : normalize(a.flight)===q);
          const ac=matches.length===1 ? matches[0] : null;
          const timestamp=data.now>1e12 ? data.now : data.now*1000;
          const at=Date.now();
          liveState.set(q,{at,delay:Math.max(0,at-timestamp)||0,ac:Number.isFinite(timestamp) && Math.abs(at-timestamp)>150000 ? null : ac});
          note.textContent='ADS-B · Đã kiểm tra '+vnClock.format(at);
          schedulePaint();
        } catch {
          retryAfter=Date.now()+5*MIN;
          note.textContent='ADS-B gián đoạn · Thử lại '+vnClock.format(retryAfter);
          break;
        }
        if (q!==queue[queue.length-1]) await new Promise(resolve=>setTimeout(resolve,1200));
      }
    } finally { polling=false; }
  }
  let frame=0;
  function schedulePaint(){
    if (!frame) frame=requestAnimationFrame(()=>{frame=0;if(active()) paint();});
  }

  /* ---------- OFP / GD ---------- */
  function flightObj(tr) {
    const vn = new Date(Number(tr.dataset.vn));
    return {
      flt: tr.dataset.flt, folderPath: tr.dataset.folder,
      dep: tr.querySelector('td.c-dep .dep-only')?.textContent || '',
      arr: tr.querySelector('td.c-arr')?.textContent || '',
      localTime: formatTime(vn),
      ngayVN: new Date(vn.getFullYear(), vn.getMonth(), vn.getDate())
    };
  }

  function record(results) {
    for (const r of results || []) {
      let ofp = !!r.ofp, gd = !!r.gd;
      if (Array.isArray(r.files) && r.files.length) {
        const f = matchFlagsFromFileNames(r.files);
        ofp = f.hasOFP; gd = f.hasGD;
      }
      docState.set(r.folderPath, { ofp, gd });
    }
    paint();
  }

  // Kết quả kiểm tra ở trang PIB cũng được hiện ở đây.
  const originalApply = window.applySpResults;
  if (typeof originalApply === 'function') {
    window.applySpResults = function (results, opts) {
      record(results);
      return originalApply(results, opts);
    };
  }

  async function checkDocs(trs, btn) {
    if (checking || !trs.length) return;
    checking = true;
    const label = btn && btn.textContent;
    if (btn) { btn.disabled = true; btn.textContent = 'Đang kiểm tra…'; }
    try {
      await ensurePibBridge();
      if (!pibBridgeOnline) throw new Error('SharePoint Bridge chưa chạy (cổng 8765)');
      const res = await fetch('http://127.0.0.1:8765/sharepoint/check', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          siteUrl: SP_SITE, lib: SP_LIB, onlyMissing: false, maxWorkers: 12,
          flights: trs.map(flightObj).map(f => ({
            flt: f.flt, folderPath: f.folderPath, stdVn: f.localTime, ngay: formatDate(f.ngayVN), dep: f.dep, arr: f.arr
          }))
        })
      });
      const data = await res.json().catch(() => ({}));
      if (!res.ok) throw new Error(data.error || 'HTTP ' + res.status);
      record(data.results);
      showToast('Đã kiểm tra OFP/GD · ' + (data.results || []).length + ' chuyến', 'success');
    } catch (e) {
      showToast(String(e.message || e).slice(0, 110), 'info');
    } finally {
      checking = false;
      if (btn && btn.isConnected) { btn.disabled = false; btn.textContent = label; }
      paint();
    }
  }

  bar.querySelector('.wh-check').addEventListener('click', e => checkDocs(rows(), e.currentTarget));
  bar.querySelector('.wh-seg').addEventListener('click', e => {
    const b = e.target.closest('button[data-f]');
    if (!b) return;
    if(filter===b.dataset.f)return;
    filter = b.dataset.f;
    bar.querySelectorAll('.wh-seg button').forEach(x => x.classList.toggle('on', x === b));
    paint();
  });

  body.addEventListener('click', e => {
    const status = e.target.closest('.wh-status');
    if (status) {
      const tr = status.closest('tr');
      const c = callsignOf(status.dataset.target || tr.dataset.flt);
      const live = status.dataset.live === '1';
      if (window.ipc) {
        window.ipc.postMessage(JSON.stringify({ cmd: 'open_flight', callsign: c.callsign, number: c.number, live }));
      } else {
        window.open(live ? 'https://www.flightradar24.com/' + c.callsign
          : 'https://www.flightradar24.com/data/flights/9g' + c.number.toLowerCase(), '_blank');
      }
      return;
    }
    const doc = e.target.closest('.wh-doc');
    if (doc) {
      const tr = doc.closest('tr');
      const type = doc.closest('td').classList.contains('c-ofp') ? 'ofp' : 'gd';
      if (doc.classList.contains('yes')) openPibActionModal(flightObj(tr), type);
      else checkDocs([tr], doc);
    }
  });

  let lastSheet;
  new MutationObserver(() => {
    if (typeof rawFlights!=='undefined' && lastSheet!==rawFlights) {
      lastSheet=rawFlights;search.value='';term='';
      filter='all';
      bar.querySelectorAll('[data-f]').forEach(b=>b.classList.toggle('on',b.dataset.f==='all'));
    }
    schedulePaint();
    poll();
  }).observe(body, { childList: true });
  document.addEventListener('visibilitychange',()=>{schedulePaint();poll();});
  new IntersectionObserver(()=>{schedulePaint();poll();}).observe(card);
  setInterval(schedulePaint, 20000);
  setInterval(poll, 30000);

  window.__whSetTheme = theme => applyTheme(theme === 'dark');
  const wanted = new URLSearchParams(location.search).get('theme');
  if (wanted) window.__whSetTheme(wanted);
  paint();
})();
