import {invoke, isTauri} from '@tauri-apps/api/core'
import {listen} from '@tauri-apps/api/event'
import {getCurrentWindow} from '@tauri-apps/api/window'
import {useState,useEffect} from 'react'
export type Reminder={id:string,before:number,interval:number,template:string}
export type Step={text:string,done:boolean}
export type Plan={title:string,nextStep:string,startedAt:number,deadline:number,variables:Record<string,string>,reminders:Reminder[]}
export const alertLevels=['normal','soon','urgent','overdue'] as const
export type AlertLevel=typeof alertLevels[number]
export type AlertPhrases=[string,string,string,string]
export type Settings={plan:Plan,steps:Step[],voice:string,speed:number,shortPauseMs:number,longPauseMs:number,muted:boolean,strong:boolean,volume:number,alarmSound:string,pulse:boolean,phrase:string,perStatePhrases:boolean,phrasesByState:AlertPhrases|null,scale:number,soonBefore:number,urgentBefore:number,locked:boolean,duration:number,byDuration:boolean}
export type Alarm={token:number,title:string,nextStep:string,phrase:string,level:AlertLevel|null,input:string,test:boolean,deadline:number,warning:string}
export type TimerEvent={id:number,settings:Settings,running:boolean}
export type AppView={saved:TimerEvent&{language:string,others:TimerEvent[]},busy:string,voiceReady:boolean,screens:number,nextAt?:number,alert?:Alarm}
export type Result={Ok?:string,Err?:string}
export const native=isTauri()
export const win=native?getCurrentWindow():null
export let en=false
export const t=(cn:string,eng:string)=>en?eng:cn
export function alertLabel(level:AlertLevel){
 const i=alertLevels.indexOf(level)
 return (en?['Normal','Soon','Urgent','Overdue']:['当前','临近','紧急','超时'])[i]
}
export function locale(lang:string){en=lang==='en';document.documentElement.lang=en?'en':'zh-CN'}
export const call=async<T=void>(name:string,data?:Record<string,unknown>|Uint8Array):Promise<T>=>{
 try{return await invoke<T>(name,data)}catch(e){
 if(en&&typeof e==='string'&&/[一-龥]/.test(e))throw await invoke<string>('translate',{message:e})
 throw e
 }
}
const params=new URLSearchParams(location.search)
const clockId=params.get('view')==='clock'?Number(params.get('event')??1):undefined
export function act(action:string,amount?:number,eventId=clockId){return call('window_action',{action,amount,eventId})}
export function on<T>(event:string,fn:(arg:T)=>void){
 if(!native)return
 const off=listen<T>(event,e=>fn(e.payload))
 return ()=>{void off.then(f=>f())}
}
export const now=Date.now
export function useTime(){
 const [time,setTime]=useState(now)
 useEffect(()=>{const tick=()=>{if(!document.hidden)setTime(now())};const id=setInterval(tick,80);document.addEventListener('visibilitychange',tick);return()=>{clearInterval(id);document.removeEventListener('visibilitychange',tick)}},[])
 return time
}
export function useView(){
 const [view,setView]=useState<AppView>()
 useEffect(()=>{
  let serial=0
  const update=()=>{const s=++serial;call<AppView>('snapshot').then(v=>{if(s!==serial)return
    locale(v.saved.language)
    if(clockId!==undefined&&v.saved.id!==clockId){
      const event=v.saved.others.find(e=>e.id===clockId)
      if(!event){setView(undefined);return}
      setView({...v,saved:{...v.saved,...event}})
    }else setView(v)})}
  const end=on('refresh',update)
  update()
  return end
 },[])
 return view
}
export const z=(n:number)=>String(n).padStart(2,'0')
export const displayTime=(t:number)=>{const d=new Date(t);return z(d.getHours())+':'+z(d.getMinutes())+':'+z(d.getSeconds())}
export const datePart=(time:number)=>{const d=new Date(time);return [d.getFullYear(),z(d.getMonth()+1),z(d.getDate())].join('-')}
export function left(t:number){return Math.ceil(t/1000)}
export function full(n:number){
 const a=Math.abs(n)
 return [Math.floor(a/3600),Math.floor(a/60)%60,a%60].map(z).join(':')
}
export const units=[{n:86400,t:'天'},{n:3600,t:'小时'},{n:60,t:'分钟'},{n:1,t:'秒'}]
export function duration(n:number){return units.map(u=>{const x=Math.floor(n/u.n);n%=u.n;return x?x+(en?['d ','h ','m ','s '][units.indexOf(u)]:u.t):''}).join('').trim()||t('0秒','0s')}
export function current(s:Settings){
 const steps=s.steps.filter(x=>x.text.trim())
 const idx=steps.findIndex(x=>!x.done)
 return {step:idx===-1?(steps.length?t('确认任务是否已完成','Confirm completion'):t('现在就开始','Get started')):steps[idx].text.trim(),total:steps.length,done:steps.filter(x=>x.done).length}
}
export const englishVars=['task','nextStep','remaining','deadline','interval','count','elapsed','duration','overdue','progress','stepCount','stepIndex','completed']
export const builtin=['任务','下一步','剩余时间','截止时间','提醒间隔','本阶段第几次','已用时间','总时长','已超时','进度','步骤总数','当前步骤序号','已完成数']
export const stepVars=(s:Settings)=>s.steps.filter(x=>x.text.trim()).map((_,i)=>t('步骤','step')+(i+1))
export const voices=()=>[
 {id:'m1',label:t('严厉催促','Stern'),gender:t('中文男声','Mandarin · Male')},
 {id:'f1',label:t('急切催办','Urgent'),gender:t('中文女声','Mandarin · Female')},
 {id:'enm',label:t('严厉催促','Stern'),gender:t('英文男声','English · Male')},
 {id:'enf',label:t('急切催办','Urgent'),gender:t('英文女声','English · Female')},
]
