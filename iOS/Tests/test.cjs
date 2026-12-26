const fs=require('fs'),vm=require('vm'),assert=require('assert').strict
const ctx=vm.createContext({})
for(const f of ['xlsx.full.min','Engine','Bridge'])vm.runInContext(fs.readFileSync(__dirname+'/../Resources/'+f+'.js','utf8'),ctx)
const now=Date.UTC(2026,11,26,12,5)
assert.equal(JSON.parse(ctx.demoCrew(now)).count,7)
for(const mode of ['CP','CM','ALL']){
 const rows=JSON.parse(ctx.flightsJSON(mode,'PQC',now))
 assert.equal(rows.find(f=>f.number==='450').route.at(-1).number,'511')
 assert(rows.some(f=>f.number==='1244' && f.waiting))
}
ctx.signal('reg/VN-A286',JSON.stringify({ac:[{r:'VN-A286',flight:'SPQ511',alt_baro:23000,seen:0}]}),now)
assert.equal(JSON.parse(ctx.flightsJSON('CP','PQC',now)).find(f=>f.number==='450').detail,'Đang bay đến PQC')
for(const file of process.argv.slice(2)){
 const info=JSON.parse(ctx.loadCrew(fs.readFileSync(file).toString('base64')))
 const rows=JSON.parse(ctx.flightsJSON('CP','PQC',now))
 console.log(info.count, rows.length)
 if(info.count===134)assert.equal(rows.find(f=>f.number==='450').route.at(-1).number,'511')
}
const X=ctx.XLSX,w=X.utils.book_new()
X.utils.book_append_sheet(w,X.utils.aoa_to_sheet([['Vị trí','Mã NV','Họ tên',26,27,28,29,30,31,1],['PQC','1234','DEMO','M','E','OFF']]),'Roster')
assert.equal(JSON.parse(ctx.loadRoster(X.write(w,{type:'base64',bookType:'xlsx'}),2026,9)).employees[0].shifts[1],'E')
console.log('OK')
