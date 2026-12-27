import {memo,useEffect,useRef,useState} from 'react'
import {ArrowRight,Check,CheckCheck,LockKeyhole,LockKeyholeOpen,Settings2,VolumeX,MoveUpRight,Volume2} from 'lucide-react'
import {motion} from 'motion/react'
import {act,current,datePart,displayTime,left,en,t,full,native,on,win,useTime,useView,z,type Settings} from './model'

const Digit=memo(function Digit({value,unit}:{value:string,unit:string}){
 const last=useRef(value)
 const old=last.current
 useEffect(()=>{last.current=value},[value])
 const half=(top:boolean,v:string,extra='')=><span className={'leaf '+(top?'upper':'lower')+' '+extra}><i className={v.length>2?'triple':''}>{v}</i></span>
 return <div className="tile">
  {half(true,value)}{half(false,value)}
  {old!==value&&<div key={value} className="flipping">{half(false,old,'previous')}{half(true,old,'fall')}{half(false,value,'land')}</div>}
  <div className="axle"/><b className="tile-unit">{unit}</b>
 </div>
})
function endLabel(stamp:number,time:number){
 const d=new Date(stamp)
 let date=datePart(stamp)===datePart(time)?t('今天','Today'):datePart(stamp)===datePart(time+86400000)?t('明天','Tomorrow'):t((d.getMonth()+1)+'月'+d.getDate()+'日',d.toLocaleDateString('en',{month:'short',day:'numeric'}))
 return date+' '+displayTime(stamp)
}
export function levelOf(s:Settings,n:number){
 return n<=0?3:n<=s.urgentBefore?2:n<=s.soonBefore?1:0
}
export function Face({s,mode=-1,simulate=false,live=false,interactive=false,origin}:{s:Settings,mode?:number,simulate?:boolean,live?:boolean,interactive?:boolean,origin?:number}){
 const time=useTime()
 const [localEpoch,setEpoch]=useState(Date.now)
 const epoch=origin??localEpoch
 useEffect(()=>setEpoch(Date.now()),[mode,s.duration,s.byDuration])
 const demo=simulate&&s.byDuration&&mode===-1
 const delta=Math.floor((time-epoch)/1000)
 const sim=demo?Math.max(1,s.duration)-Math.max(0,delta)%Math.max(1,s.duration):left(s.plan.deadline-time)
 const ticks=Math.max(0,delta)
 const seconds=mode<0?sim:mode===1?s.soonBefore-ticks%Math.max(1,s.soonBefore-s.urgentBefore):mode===2?s.urgentBefore-ticks%Math.max(1,s.urgentBefore):-ticks
 const stage=mode<0?levelOf(s,seconds):mode
 const end=demo||mode>=0?epoch+(ticks+seconds)*1000:s.plan.deadline
 const n=Math.abs(seconds)
 const nums=n>=86400?[Math.floor(n/86400),Math.floor(n/3600)%24]:[Math.floor(n/3600)]
 nums.push(Math.floor(n/60)%60,n%60)
 const status=(en?['Left','Soon','Now','Late']:['剩余','临近','紧急','超时'])[stage]
 const percent=mode>=0?[82,52,13,100][mode]:seconds<=0?100:Math.min(100,seconds/(demo?s.duration:Math.max(1,(s.plan.deadline-s.plan.startedAt)/1000))*100)
 const task=current(s)
 return <section className={'face urgency-'+stage+(nums.length===4?' days':'')} aria-label={status+full(n)}>
   <header className="clock-top plate"><b>{status}</b><strong title={s.plan.title}>{s.plan.title||t('未命名任务','Untitled task')}</strong><span>{s.muted?t('静音 · ','Muted · '):''}{endLabel(end,time)}</span></header>
   <div className="tile-row">{nums.map((v,i)=><Digit key={nums.length-i} value={z(v)} unit={(en?['DAY','HR','MIN','SEC']:['天','时','分','秒'])[4-nums.length+i]}/>)}</div>
   <footer className="clock-bottom plate">
    <span className="time-rail"><i style={{width:Math.max(1,percent)+'%'}}/></span>
    <ArrowRight strokeWidth={2.55}/><strong title={task.step}>{task.step}</strong>
    {stage===3?<button className="end-label" onClick={()=>live&&act('complete')}>{t('确认结束','Finish')}</button>
    :task.total>1&&<button className="steps-mark" title={t('完成当前步骤','Complete step')} onClick={()=>live&&act('step')}>{interactive?<Check size={16}/>:null}{task.done}/{task.total}</button>}
   </footer>
 </section>
}
export function Clock(){
 const view=useView()
 const [enabled,setEnabled]=useState(false)
 const [menu,setMenu]=useState(false)
 const [pulse,setPulse]=useState(0)
 const drag=useRef<{x:number,y:number}|null>(null)
 useEffect(()=>on<boolean>('interactive',v=>{setEnabled(v);if(!v){drag.current=null;setMenu(false)}}),[])
 useEffect(()=>on('pulse',()=>setPulse(n=>n+1)),[])
 if(!view?.saved.running)return null
 const s=view.saved.settings
 const buttons=[{label:'编辑倒计时',action:'edit',icon:Settings2},{label:s.locked?'解除固定':'固定位置',action:'lock',icon:s.locked?LockKeyholeOpen:LockKeyhole},{label:s.muted?'恢复声音':'静音',action:'mute',icon:s.muted?Volume2:VolumeX},{label:'移回主屏',action:'home',icon:MoveUpRight},{label:'完成当前步骤',action:'step',icon:Check},{label:'结束计时',action:'complete',icon:CheckCheck}]
 return <div className={'floating '+(enabled?'available':'')} onContextMenu={e=>{e.preventDefault();if(enabled)setMenu(true)}}
   onMouseDown={e=>{if(!enabled||e.button!==0||(e.target as Element).closest('button'))return
    if(menu){setMenu(false);return}
    if(e.detail===2){drag.current=null;void act('edit');return}
    if(!s.locked)drag.current={x:e.screenX,y:e.screenY}}}
   onMouseMove={e=>{const a=drag.current;if(a&&e.buttons===1&&Math.hypot(e.screenX-a.x,e.screenY-a.y)>4){drag.current=null;void win?.startDragging()}}}
   onMouseUp={()=>{drag.current=null}}
   onWheel={e=>{if(native&&enabled&&!s.locked)void act('resize',e.deltaY<0?.05:-.05)}}>
   <motion.div key={pulse} className="float-box" animate={pulse?{scale:[1,1.091,1,1.091,1]}:{scale:1}} transition={{duration:1.45,ease:'easeInOut'}}><Face s={s} live interactive={enabled}/></motion.div>
   {menu&&<div className="pin-menu">{buttons.map(b=><button key={b.action} onClick={()=>{setMenu(false);void act(b.action)}}><b.icon size={15}/>{en?({edit:'Edit',lock:s.locked?'Unlock':'Lock',mute:s.muted?'Unmute':'Mute',home:'Recenter',step:'Complete step',complete:'Finish'} as Record<string,string>)[b.action]:b.label}</button>)}</div>}
 </div>
}
