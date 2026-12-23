
/* The admin page "Storage" (storage.rs): the numbers and two charts for every S3 remote, by
   uPlot (above). Asked again every so often, only while the page is seen; the clock is the
   browser's. The texts come with the page (data-texts). */
(function(){
"use strict";
var d=document,box=d.getElementById("storage");if(!box||!window.uPlot)return;
var T=JSON.parse(box.dataset.texts),lang=d.documentElement.lang,from=box.dataset.from,boxes={},timer=0,busy=false;
var C={fg:"#c9ccd1",dim:"#7d828c",grid:"#1c202a",p50:"#7fd4f5",p95:"#f5c76b",worst:"#8a6fd8",reads:"#3f5fae",bad:"#ff6b6b"};
var font='12px "JetBrains Mono", ui-monospace, monospace';
var X=[];
function num(x,n){return x.toLocaleString(lang,{maximumFractionDigits:n||0})}
/* a wait: ms, from a second on seconds */
function wait(ms){return ms==null?"—":ms<1000?num(ms,ms<10?1:0)+" "+T.ms:num(ms/1000,ms<10000?2:1)+" "+T.s}
function size(b){var u=T.units.split(" "),i=0;while(b>=1000&&i<4){b/=1000;i++}return num(b,i>1&&b<100?1:0)+" "+u[i]}
function two(n){return(n<10?"0":"")+n}
function clock(t){var x=new Date(t*1000);return two(x.getHours())+":"+two(x.getMinutes())}
function day(t){var x=new Date(t*1000);return two(x.getDate())+"."+two(x.getMonth()+1)}
function el(tag,cls,text){var e=d.createElement(tag);if(cls)e.className=cls;if(text!=null)e.textContent=text;return e}
function say(t){var p=box.querySelector(".say")||box.insertBefore(el("p","say gold"),box.firstChild);p.textContent=t;p.hidden=!t}

/* the numbers over the charts: a name and a value each; a trouble is seen only if there is one */
function cards(s){var r=s.numbers,out=el("dl","cards"),n=function(k){return Math.round(r[k]||0)};
function put(name,value,cls){var i=el("div",cls);i.append(el("dt","",name),el("dd","",value));out.append(i)}
if(n("requests")){put(T.median,wait(r.p50),"p50");put(T.p95,wait(r.p95),"p95");put(T.worst,wait(r.worst),"worst");
if(r.read>0&&r.bytes>1e6){var v=r.bytes/r.read/1e6;put(T.speed,num(v,v<100?1:0)+" "+T.units.split(" ")[2]+"/"+T.s)}
put(T.reads,num(n("requests")));put(T.got,size(r.bytes||0))}
if(n("refused"))put(T.refused,num(n("refused")));
if(n("failed"))put(T.failed,num(n("failed")),"bad");
if(n("retries"))put(T.retries,num(n("retries")),"gold");
if(n("lists"))put(T.lists,num(n("lists"))+" · "+wait(r.lists_p50)+" / "+wait(r.lists_p95));
return out}

function ticks(u,vals){var step=vals.length>1?vals[1]-vals[0]:0,was="";
return vals.map(function(t){if(step>=86400)return day(t);var x=day(t),s=clock(t);if(x!=was&&was)s+="\n"+x;was=x;return s})}
function xAxis(){return{stroke:C.dim,font:font,grid:{stroke:C.grid,width:1},ticks:{stroke:C.grid},values:ticks,space:70,size:44}}
/* half a step more at both ends: the last bar is seen whole */
var X_SCALE={time:true,range:function(u,a,b){var h=X.length>1?(X[1]-X[0])/2:30;return[a-h,b+h]}};
/* of a logarithmic axis: the decades only */
function decades(u,v){return v.map(function(x){var e=Math.log10(x);return Math.abs(e-Math.round(e))<1e-9?x:null})}
function opts(w,h,more){return Object.assign({width:w,height:h,padding:[8,12,0,0],
cursor:{sync:{key:"storage"},drag:{x:true,y:false},points:{size:6}},legend:{live:true}},more)}
function when(u,t){return t==null?"—":day(t)+" "+clock(t)}
function chart(host,w,s){return new uPlot(opts(w,230,{
scales:{x:X_SCALE,y:{distr:3,range:function(u,a,b){return a==null?[1,1000]:[Math.pow(10,Math.floor(Math.log10(Math.max(a,1)))),Math.pow(10,Math.ceil(Math.log10(Math.max(b,10))))]}}},
axes:[xAxis(),{stroke:C.dim,font:font,size:64,grid:{stroke:C.grid,width:1,filter:decades},ticks:{stroke:C.grid,filter:decades},filter:decades,
values:function(u,v){return v.map(function(x){return x==null?"":wait(x)})}}],
series:[{label:T.time,value:when},
{label:T.median,stroke:C.p50,width:2,points:{size:5},value:function(u,v){return wait(v)}},
{label:T.p95,stroke:C.p95,width:1.5,points:{size:4},value:function(u,v){return wait(v)}},
{label:T.worst,stroke:C.worst,width:0,points:{show:true,size:5,stroke:C.worst,fill:C.worst},paths:function(){return null},value:function(u,v){return wait(v)}}]}),
data(s,["p50","p95","worst"]),host)}
function bars(host,w,s){var b=uPlot.paths.bars({size:[.8,24]});return new uPlot(opts(w,130,{
scales:{x:X_SCALE,y:{range:function(u,a,b){return[0,Math.max(b||0,4)*1.05]}}},
axes:[xAxis(),{stroke:C.dim,font:font,size:64,space:26,grid:{stroke:C.grid,width:1},ticks:{stroke:C.grid},
values:function(u,v){return v.map(function(x){return x%1?"":num(x)})}}],
series:[{label:T.time,value:when},
{label:T.count,stroke:C.reads,fill:C.reads,paths:b,points:{show:false},value:function(u,v){return num(v||0)}},
{label:T.bad,stroke:C.bad,fill:C.bad,paths:b,points:{show:false},value:function(u,v){return num(v||0)}}]}),
data(s,["requests","bad"]),host)}
function data(s,names){return[X].concat(names.map(function(n){return(s.charts[n]||X.map(function(){return null})).map(function(x){return x||null})}))}

function draw(v){
X=[];for(var i=0;i<v.points;i++)X.push(v.from+i*v.step);
if(!v.stores.length){say(T.nostore);return}say("");
v.stores.forEach(function(s){var b=boxes[s.name];
if(!b){b=boxes[s.name]={root:el("section","store")};
b.root.append(el("h3","",s.name),b.cards=el("div"),b.none=el("p","dim",T.none),b.wait=el("p","cap",T.wait),b.a=el("div"),b.count=el("p","cap",T.count),b.b=el("div"));box.append(b.root)}
var any=Math.round(s.numbers.requests||0)>0;
b.cards.replaceChildren(cards(s));b.none.hidden=any;
[b.wait,b.a,b.count,b.b].forEach(function(e){e.hidden=!any});
if(!any)return;
if(b.one){b.one.setData(data(s,["p50","p95","worst"]));b.two.setData(data(s,["requests","bad"]))}
else{b.one=chart(b.a,b.a.clientWidth,s);b.two=bars(b.b,b.b.clientWidth,s)}});
}

function ask(){clearTimeout(timer);if(d.hidden||busy)return;busy=true;
fetch(from,{credentials:"same-origin",redirect:"manual",headers:{Accept:"application/json"}}).then(function(r){
if(!r.ok){say(r.status==502?T.noprom:r.status>=500?T.gone:T.signin);return r.status>=500?30:0}
return r.json().then(function(v){draw(v);return 60})},function(){say(T.gone);return 30})
.then(function(next){busy=false;clearTimeout(timer);if(next&&!d.hidden)timer=setTimeout(ask,next*1000)})}
d.addEventListener("visibilitychange",function(){if(d.hidden)clearTimeout(timer);else ask()});
/* the window's width, and the font once it is there */
var last=0;
new ResizeObserver(function(){var w=box.clientWidth;if(w==last)return;last=w;
Object.keys(boxes).forEach(function(k){var b=boxes[k];if(b.one&&!b.a.hidden){b.one.setSize({width:b.a.clientWidth,height:230});b.two.setSize({width:b.b.clientWidth,height:130})}})}).observe(box);
if(d.fonts&&d.fonts.ready)d.fonts.ready.then(function(){Object.keys(boxes).forEach(function(k){var b=boxes[k];if(b.one){b.one.redraw(false,true);b.two.redraw(false,true)}})});
ask();
})();
