import {Button,Label,Slider} from '@heroui/react'
import {Pause,RotateCcw,SlidersHorizontal} from 'lucide-react'
import {t} from './model'
import type {PageProps} from './Controls'
import {insertionRange} from './scriptTokens'

// A pause is additive, even if a user selects a word. Snap to the right edge
// of an existing variable or pause tag so its syntax always stays intact.
export function insertAtCursor(
 field:HTMLTextAreaElement | null | undefined, tag:string,
 update:(text:string)=>void, error:(message:string)=>void, additive=false,
){
 if(!field)return
 const text=field.value
 const [start,end]=insertionRange(text,additive?field.selectionEnd:field.selectionStart,field.selectionEnd)
 const next=text.slice(0,start)+tag+text.slice(end)
 const limit=field.maxLength<0?2000:field.maxLength
 if(next.length>limit){
  error(t('插入后将超过 '+limit+' 字，请先缩短文案。','Shorten the text before inserting. The limit is '+limit+' characters.'))
  return
 }
 update(next)
 requestAnimationFrame(()=>{
  if(!field.isConnected||field.value!==next)return
  field.focus()
  field.setSelectionRange(start+tag.length,start+tag.length)
 })
}

type PauseProps={
 field:()=>HTMLTextAreaElement | null | undefined
 update:(text:string)=>void
 error:PageProps['error']
}
export function PauseTools({field,update,error}:PauseProps){
 const label=t('插入停顿','Insert pause')
 return <div className="pause-tools" role="group" aria-label={label}>
  <span><Pause size={14} aria-hidden/>{label}</span>
  {[0.5,1,2].map(seconds=>{
   const tag=t('[停顿'+seconds+'秒]','[pause '+seconds+'s]')
   return <Button key={seconds} size="sm" variant="secondary"
    aria-label={t('插入 '+seconds+' 秒停顿','Insert '+seconds+'s pause')}
    onPress={()=>insertAtCursor(field(),tag,update,error,true)}>
     {seconds}{t(' 秒','s')}
   </Button>
  })}
 </div>
}

const defaults={speed:1,shortPauseMs:150,longPauseMs:350}
export function SpeechRhythm({s,change}:Pick<PageProps,'s'|'change'>){
 const rows=[
  {key:'speed',label:t('语速','Speed'),min:0.6,max:1.6,step:0.05},
  {key:'shortPauseMs',label:t('逗号短停','Comma pause'),min:0,max:1000,step:50},
  {key:'longPauseMs',label:t('句末长停','Sentence pause'),min:0,max:2000,step:50},
 ] as const
 return <section className="speech-rhythm">
  <div className="line">
   <h2><SlidersHorizontal/>{t('播报节奏','Speech pacing')}</h2>
   <Button variant="ghost" size="sm" className="text-accent" onPress={()=>change(defaults)}>
    <RotateCcw/>{t('恢复默认节奏','Reset pacing')}
   </Button>
  </div>
  <p className="hint">{t('应用到所有提醒。停顿设为 0 即关闭。','Applies to all reminders. Set a pause to 0 to turn it off.')}</p>
  <div className="rhythm-sliders">
   {rows.map(({key,label,min,max,step})=>{
    const value=s[key]??defaults[key]
    const display=key==='speed'?value.toFixed(2)+'×':value?value+' ms':t('关闭','Off')
    return <Slider key={key} aria-label={label} minValue={min} maxValue={max} step={step}
     value={value} onChange={v=>change({[key]:Math.round(Number(v)*100)/100})}>
     <Label>{label}</Label>
     <Slider.Output>{display}</Slider.Output>
     <Slider.Track><Slider.Fill/><Slider.Thumb/></Slider.Track>
    </Slider>
   })}
  </div>
 </section>
}
