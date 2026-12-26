// Calendar days, UTC+7. Only included by WorkHub-owned pages.
(() => {
 const root=document.documentElement;
 const hex=n=>'#'+n.toString(16).padStart(6,'0');
 const calendar=__WORKHUB_DATES__;
 let applied=-1;
 function refresh(){
   const day=Math.floor((Date.now()+25200000)/86400000);
   if(day===applied)return;
   applied=day;
   const e=calendar.find(x=>x.start<=day&&day<=x.end);
   if(!e){delete root.dataset.festival;return}
   root.dataset.festival=e.key;
   const vars={scene:'url("/scene-'+e.key+'.png")',deep:hex(e.deep),shine:hex(e.ink),brand:hex(e.light),
     curve:['flag','national','temple','labour','culture'].includes(e.key)?'10px':['pink','rose','lotus','balloon'].includes(e.key)?'24px':'17px',
     occasion:JSON.stringify(e.title+'   /   '+e.stamp)};
   for(const [k,v] of Object.entries(vars))root.style.setProperty('--fest-'+k,v)
 }
 refresh();
 setInterval(refresh,30000);
 document.addEventListener('visibilitychange',refresh);
})();
(() => {
 const reduced=matchMedia('(prefers-reduced-motion: reduce)');
 let last=0;
 document.addEventListener('pointerdown',e=>{
   const key=document.documentElement.dataset.festival;
   if(!key||reduced.matches||e.button!==0||!e.isPrimary||!e.target.closest('.topbar,.sun-field,body>.toolbar')||e.target.closest('button,a,select,input,textarea,label')||performance.now()-last<550)return;
   last=performance.now();
   for(let i=0;i<9;i++){
     const dot=document.createElement('span'),a=i*Math.PI*2/9;
     dot.textContent=key==='snow'?'❄':['rose','pink','tet'].includes(key)?'✿':'✦';
     dot.setAttribute('aria-hidden','true');
     dot.style.cssText='position:fixed;z-index:9000;pointer-events:none;color:var(--fest-shine);font:16px/1 sans-serif;left:'+(e.clientX-8)+'px;top:'+(e.clientY-8)+'px';
     document.body.appendChild(dot);
     const anim=dot.animate([{transform:'scale(.3)',opacity:0},{opacity:1,offset:.18},{transform:'translate('+Math.round(Math.cos(a)*58)+'px,'+Math.round(Math.sin(a)*46-14)+'px) rotate(75deg) scale(.75)',opacity:0}],{duration:640,easing:'ease-out'});
     anim.onfinish=anim.oncancel=()=>dot.remove();
   }
 },{passive:true});
})();
