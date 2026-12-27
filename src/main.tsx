import {createRoot} from 'react-dom/client'
import {useEffect,useRef,useState} from 'react'
import {ShieldAlert,ArrowRight,CornerDownLeft} from 'lucide-react'
import {alertLabel,call,t,win,useView,on,type Alarm} from './model'
import {Clock} from './Flip'
import {Editor} from './Editor'
import {DesktopPreview} from './DesktopPreview'
import './app.css'
import './chinese.css'

function Prompt({a}:{a:Alarm}){
 const [value,setValue]=useState(a.input)
 const [wrong,setWrong]=useState(false)
 const [holding,hold]=useState(false)
 const input=useRef<HTMLInputElement>(null)
 useEffect(()=>{
  let timer=0
  const reset=()=>{clearTimeout(timer);timer=0;hold(false)}
  const down=(e:KeyboardEvent)=>{
    if(e.key==='Escape'&&!e.repeat&&!timer&&!e.isComposing){
     hold(true);timer=window.setTimeout(()=>void call('release_alert',{token:a.token,value:'',emergency:true}),3000)
    }
  }
  const up=(e:KeyboardEvent)=>{if(e.key==='Escape')reset()}
  window.addEventListener('keydown',down)
  window.addEventListener('keyup',up)
  window.addEventListener('blur',reset)
  const off=on<[number,string,string]>('phrase-input',([id,v,source])=>{
   if(a.token===id&&source!==win?.label){setValue(v);setWrong(false)}
  })
  input.current?.focus()
  return ()=>{off?.();clearTimeout(timer);window.removeEventListener('keydown',down);window.removeEventListener('keyup',up);window.removeEventListener('blur',reset)}
 },[a.token])
 async function release(){
  const ok=await call<boolean>('release_alert',{token:a.token,value,emergency:false})
  if(!ok){setWrong(true);input.current?.focus();input.current?.select()}
 }
 return <div className="alarm-wrap" onMouseDown={e=>{if(!(e.target as Element).closest('button,input'))input.current?.focus()}}>
  <section className="alarm-console">
   <div className="alert-stripe"/>
   <div className="alarm-id"><ShieldAlert size={20}/> {a.test?t('演练模式','DRILL MODE'):t('一级警报','LEVEL 01')}{a.level&&' · '+alertLabel(a.level)}<span>ON THE BRINK &nbsp; / &nbsp; {a.test?'DRILL':'ALERT'}</span></div>
   <h1>{a.title}</h1>
   <p><ArrowRight size={18}/><b>{a.nextStep}</b></p>
   <div className="code-panel">
    <label htmlFor="pass">{t('输入以下文字解除所有屏幕的警报','Type this phrase to dismiss on all screens')}</label>
    <strong>{a.phrase}</strong>
    <div className="flex gap-2">
     <input id="pass" autoComplete="off" ref={input} value={value} placeholder={t('在这里输入上方文字','Enter phrase')} maxLength={160} onKeyDown={e=>{if(e.key==='Enter'&&!e.nativeEvent.isComposing)void release()}}
      onChange={e=>{setWrong(false);setValue(e.target.value);void call('share_input',{token:a.token,value:e.target.value,source:win?.label||''})}}/>
     <button onClick={release}>{t('解除','Clear')} <CornerDownLeft size={16}/></button>
    </div>
   </div>
   <div className="escape-hint">{wrong?t('输入内容不一致，请再试一次','Incorrect phrase. Try again.'):a.warning||t('按住 Esc 3 秒可紧急退出本次警报','Emergency exit · hold Esc for 3 seconds')}</div>
   {holding&&<div className="hold-bar"/>}
  </section>
 </div>
}
function AlarmView(){
 const a=useView()?.alert
 return a?<Prompt key={a.token} a={a}/>:null
}
const mode=new URLSearchParams(location.search).get('view')
createRoot(document.getElementById('root')!).render(mode==='clock'?<Clock/>:mode==='preview'?<DesktopPreview/>:mode==='alarm'?<AlarmView/>:<Editor/>)
