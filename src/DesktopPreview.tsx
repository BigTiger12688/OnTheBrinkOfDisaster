import {useEffect,useMemo,useState} from 'react'
import {Face} from './Flip'
import {call,locale,on,t,type Settings} from './model'

type Draft={settings:Settings,mode:number,simulate:boolean,language:string}

// Merge pointer events at frame boundaries. Serialize the native calls so a
// delayed resize can never reopen a preview after the last hide.
let queue:Draft|null|undefined
let sending=false
async function send(next:Draft|null){
 queue=next
 if(sending)return
 sending=true
 try{
  while(queue!==undefined){
   const draft=queue
   queue=undefined
   await call('show_clock_preview',{draft})
  }
 }finally{sending=false}
}

export function useDesktopPreview(s:Settings,mode:number,keep:boolean,language:string,error:(message:string)=>void){
 const [shown,show]=useState(false)
 const threshold=mode===1?s.soonBefore:mode===2?s.urgentBefore:0
 const origin=useMemo(()=>Date.now(),[s.duration,s.byDuration,mode,keep,threshold])
 const settings=useMemo(()=>mode>=0||!keep&&s.byDuration?{...s,plan:{...s.plan,startedAt:origin}}:s,[s,mode,keep,origin])
 useEffect(()=>{
  if(!shown)return
  const close=()=>show(false)
  const key=(e:KeyboardEvent)=>{if(e.key==='Escape'&&!e.isComposing)close()}
  const off=on('clock-preview-ended',close)
  const edit=on('edit',close)
  window.addEventListener('keydown',key)
  return ()=>{
   off?.();edit?.()
   window.removeEventListener('keydown',key)
   void send(null).catch(e=>error(String(e)))
  }
 },[shown,error])
 useEffect(()=>{
  if(!shown)return
  const frame=requestAnimationFrame(()=>{
   void send({settings,mode,simulate:!keep,language}).catch(e=>{show(false);error(String(e))})
  })
  return ()=>cancelAnimationFrame(frame)
 },[shown,settings,mode,keep,language,error])
 return {shown,show,origin}
}

export function DesktopPreview(){
 const [draft,set]=useState<Draft|null>(null)
 useEffect(()=>on<Draft|null>('draft',value=>{
  if(value)locale(value.language)
  set(value)
 }),[])
 if(!draft)return null
 const {settings,mode,simulate}=draft
 return <div className="size-test">
  <div className="floating"><div className="float-box">
   <Face s={settings} mode={mode} simulate={simulate} origin={settings.plan.startedAt}/>
  </div></div>
  <div className="preview-caption"><span>{t('桌面预览','Preview')} · {Math.round(settings.scale*100)}%　{t('Esc 退出','Esc to exit')}</span></div>
 </div>
}
