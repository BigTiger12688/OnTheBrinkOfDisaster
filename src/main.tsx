import {createRoot} from 'react-dom/client'
import {useEffect,useRef,useState} from 'react'
import {ShieldAlert,ArrowRight,CornerDownLeft} from 'lucide-react'
import {alertLabel,call,t,win,useView,on,type Alarm} from './model'
import {Clock} from './Flip'
import {Editor} from './Editor'
import {DesktopPreview} from './DesktopPreview'
import './app.css'
import './chinese.css'

import {comparePhrase} from './phrase'

function character(ch:string){
 if(/\s/u.test(ch))return t('空格','space')
 if(/\p{Cf}/u.test(ch))return 'U+'+ch.codePointAt(0)!.toString(16).toUpperCase()
 return t('「'+ch+'」','“'+ch+'”')
}
function explanation(d:ReturnType<typeof comparePhrase>,submitted:boolean){
 const n=d.index+1
 if(d.match)return t('内容一致，按回车解除警报。','Match. Press Enter to dismiss.')
 if(d.prefix&&!submitted)return ''
 if(d.extra){
  const actual=character(d.typed[d.index])
  return t('第 '+n+' 位多输入了'+actual+'，请删除。','Extra '+actual+' at position '+n+'. Delete it.')
 }
 const want=character(d.expected[d.index])
 if(d.missing)return t('第 '+n+' 位缺少'+want+'。','Missing '+want+' at position '+n+'.')
 const got=character(d.typed[d.index])
 return t('第 '+n+' 位应为'+want+'，实际输入了'+got+'。','Position '+n+' needs '+want+', you typed '+got+'.')
}

function Prompt({a}:{a:Alarm}){
 const [value,setValue]=useState(a.input)
 const [submitted,setSubmitted]=useState(false)
 const [error,setError]=useState('')
 const input=useRef<HTMLInputElement>(null)
 const composing=useRef(false)
 const sending=useRef(false)
 const d=comparePhrase(a.phrase,value)
 const wrong=!d.match&&(!d.prefix||submitted)
 const hint=explanation(d,submitted)
 function update(text:string){
  setValue(text);setSubmitted(false);setError('')
 }
 function share(text:string){
  update(text)
  void call('share_input',{token:a.token,value:text,source:win?.label||''}).catch(e=>setError(String(e)))
 }
 useEffect(()=>{
  const off=on<[number,string,string]>('phrase-input',([id,v,source])=>{
   if(a.token===id&&source!==win?.label&&!composing.current&&input.current){input.current.value=v;update(v)}
  })
  input.current?.focus()
  return off
 },[a.token])
 async function release(){
  const field=input.current
  if(!field||composing.current||sending.current)return
  // React can still have the previous value on the final IME commit.
  const text=field.value
  const result=comparePhrase(a.phrase,text)
  update(text)
  if(!result.match){
   setSubmitted(true)
   field.focus()
   field.setSelectionRange(result.start,result.end)
   return
  }
  sending.current=true
  try{
   const ok=await call<boolean>('release_alert',{token:a.token,value:text})
   if(!ok)setError(t('未能确认当前警报，请核对屏幕上的最新提示。','Could not confirm this alert. Check the current prompt.'))
  }catch(e){setError(String(e))}
  finally{sending.current=false}
 }
 return <div className="alarm-wrap" onMouseDown={e=>{if(!(e.target as Element).closest('button,input'))input.current?.focus()}}>
  <section className="alarm-console">
   <div className="alert-stripe"/>
   <div className="alarm-id"><ShieldAlert size={20}/> {a.test?t('演练模式','DRILL MODE'):t('一级警报','LEVEL 01')}{a.level&&' · '+alertLabel(a.level)}<span>ON THE BRINK &nbsp; / &nbsp; {a.test?'DRILL':'ALERT'}</span></div>
   <h1>{a.title}</h1>
   <p><ArrowRight size={18}/><b>{a.nextStep}</b></p>
   <div className="code-panel">
    <div className="phrase-status">
     <label htmlFor="pass">{t('输入以下文字解除警报','Type the phrase to dismiss')}</label>
     <span>{t('文案 ','Target ')}{d.expected.length}{t(' 字','')} · {t('已输入 ','Typed ')}<b>{d.typed.length}</b>{t(' 字','')}</span>
    </div>
    <strong id="target-phrase"><span className="matched">{d.expected.slice(0,d.index).join('')}</span>{d.index<d.expected.length&&<mark className={wrong?'different':''}>{d.expected[d.index]}</mark>}{d.expected.slice(d.index+1).join('')}</strong>
    <div className="flex gap-2">
     <input id="pass" autoComplete="off" spellCheck={false} onPaste={e=>e.preventDefault()} onDrop={e=>e.preventDefault()} ref={input} defaultValue={a.input}
      aria-describedby="target-phrase ack-hint" aria-invalid={wrong} placeholder={t('在这里输入上方文字','Enter phrase')} maxLength={160}
      onCompositionStart={()=>{composing.current=true}}
      onCompositionEnd={e=>{composing.current=false;share(e.currentTarget.value)}}
      onKeyDown={e=>{if(e.key==='Enter'&&!e.nativeEvent.isComposing&&e.keyCode!==229&&!composing.current){e.preventDefault();void release()}}}
      onChange={e=>{if(!composing.current&&!(e.nativeEvent as InputEvent).isComposing)share(e.currentTarget.value)}}/>
     <button onClick={release}>{t('解除','Clear')} <CornerDownLeft size={16}/></button>
    </div>
   </div>
   <div id="ack-hint" className={'ack-hint '+(error||wrong?'different':d.match?'matched':'')} role="status">{error||hint||a.warning||(
    a.test?t('演练不会保存到下一次启动。','Tests do not resume on restart.'):
    t('请逐字输入。未解除的警报会在下次启动时恢复。','Type the exact phrase. Unconfirmed alerts resume on restart.')
   )}</div>
  </section>
 </div>
}
function AlarmView(){
 const a=useView()?.alert
 return a?<Prompt key={a.token} a={a}/>:null
}
const mode=new URLSearchParams(location.search).get('view')
createRoot(document.getElementById('root')!).render(mode==='clock'?<Clock/>:mode==='preview'?<DesktopPreview/>:mode==='alarm'?<AlarmView/>:<Editor/>)
