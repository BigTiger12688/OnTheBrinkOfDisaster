import {useEffect,useLayoutEffect,useState,useRef} from 'react'
import {Button,Chip,Input,TextArea} from '@heroui/react'
import {AlarmClock,AudioLines,BellRing,Check,ChevronDown,ChevronUp,CircleCheck,Clock3,Languages,MessageSquareText,Minus,Monitor,MousePointer2,Play,Plus,Scan,Square,Volume2,X,ShieldAlert,Headphones,Radio,ChevronRight} from 'lucide-react'
import {motion} from 'motion/react'
import {Face} from './Flip'
import {useDesktopPreview} from './DesktopPreview'
import {AlarmSound} from './AlarmSound'
import {EventSwitcher} from './EventSwitcher'
import {PhraseFields,TestLevel,dismissalValues} from './DismissalPhrases'
import {validPhrase} from './phrase'
import {alertLevels,type AlertLevel} from './model'
import {CardEditor} from './CardEditor'
import {PauseTools,SpeechRhythm} from './SpeechTools'
import {act,call,current,datePart,displayTime,en,on,t,useView,voices,win,z,type AppView,type Plan,type Settings} from './model'
import {Heading,IconBtn,Period,Scale,Toggle,type PageProps} from './Controls'

function Timing({s,change,keep,view,error}:PageProps){
 const task=current(s)
 const update=(p:Partial<Plan>)=>change({plan:{...s.plan,...p}})
 const swap=(i:number,j:number)=>{
  const a=[...s.steps];[a[i],a[j]]=[a[j],a[i]];change({steps:a})
 }
 const [mode,setMode]=useState(-1)
 const {shown,show,origin}=useDesktopPreview(s,mode,keep,view.saved.language,error)
 const setStep=(i:number,text:string,done:boolean)=>change({steps:s.steps.map((a,k)=>k===i?{text,done}:a)})
 function add(){
  change({steps:[...s.steps,{text:'',done:false}]})
  requestAnimationFrame(()=>document.querySelector<HTMLInputElement>('.step-entry:last-child input')?.focus())
 }
 const tabs=[t('当前','Live'),t('临近','Soon'),t('紧急','Urgent'),t('超时','Late')]
 const scale=Math.round(s.scale*100)
 const width=Math.round(610*s.scale)*.905
 const invalid=s.soonBefore<=s.urgentBefore
 const max=[999,23,59,59],div=[86400,3600,60,1]
 const vals=div.map((n,i)=>Math.floor(s.duration/n)%(max[i]+1))
 return <div className="columns">
 <section className="pane">
  <Heading title={t('倒计时','Countdown')} desc={t('时钟和语音会自动跟进第一条未完成的步骤。','The clock and voice follow your first unfinished step.')}/>
  <label className="field-label" htmlFor="title">{t('任务名称','Task name')}</label>
  <Input className="w-full" id="title" maxLength={120} value={s.plan.title} placeholder={t('你要完成什么？','What is due?')} onChange={e=>update({title:e.target.value})}/>
  <div className="line mt-6 mb-3"><h2>{t('计时方式','Timer')}</h2>
  <div className="segmented">{[t('倒数时长','Duration'),t('指定截止时间','Deadline')].map((item,i)=>
   <button key={i} aria-pressed={s.byDuration===(i===0)} onClick={()=>change({byDuration:i===0,plan:{...s.plan,deadline:i===1&&s.byDuration&&!keep?Date.now()+s.duration*1000:s.plan.deadline}})}>{item}</button>)}</div></div>
  {s.byDuration?<><div className="time-inputs">{vals.map((x,i)=>{
    const unit=(en?['Days','Hours','Min','Sec']:['天','时','分','秒'])[i]
    return <label key={i}><input value={i?z(x):x} aria-label={unit} inputMode="numeric" onFocus={e=>e.target.select()} onClick={e=>e.currentTarget.select()}
    onChange={e=>{
     const raw=e.target.value.replace(/\D/g,'').slice(i?-2:-3)
     change({duration:Math.max(0,Math.min(999*86400,s.duration+(Math.min(max[i],Number(raw))-x)*div[i]))})
    }}/><span>{unit}</span></label>
  })}</div>
  <div className="preset">{[900,1800,3600,7200,86400].map((n,i)=><Button key={n} size="sm" variant={n===s.duration?'secondary':'ghost'} onPress={()=>change({duration:n})}>{(en?['15 min','30 min','1 hr','2 hrs','1 day']:['15 分钟','30 分钟','1 小时','2 小时','1 天'])[i]}</Button>)}</div></>:
  <Input className="w-full" aria-label={t('截止时间','Deadline')} type="datetime-local" step={1} value={datePart(s.plan.deadline)+'T'+displayTime(s.plan.deadline)} onChange={e=>{const d=new Date(e.target.value);if(Number.isFinite(+d))update({deadline:+d})}}/>}
  <div className="rule"/>
  <div className="line mb-3"><div className="flex items-center gap-2"><h2>{t('下一步','Next steps')}</h2><Chip size="sm">{task.done+' / '+task.total}</Chip></div>
  <Button variant="ghost" size="sm" className="text-accent" onPress={add}><Plus/>{t('添加步骤','Add step')}</Button></div>
  <div className="step-list">
  {s.steps.map((x,i)=><div className={'step-entry '+(x.done?'done':'')} key={i}>
   <button role="checkbox" aria-label={t('完成步骤 ','Complete step ')+(i+1)} aria-checked={x.done} onClick={()=>setStep(i,x.text,!x.done)}>{x.done?<Check size={14} strokeWidth={3}/>:i+1}</button>
   <input aria-label={t('步骤 ','Step ')+(i+1)} value={x.text} placeholder={t('写下一项具体行动','Add an action')} maxLength={160} onChange={e=>setStep(i,e.target.value,x.done)}
   onKeyDown={e=>{if(e.key==='Enter'&&!e.nativeEvent.isComposing)add()}}/>
   <IconBtn title={t('上移','Move up')} disabled={!i} press={()=>swap(i,i-1)}><ChevronUp/></IconBtn>
   <IconBtn title={t('下移','Move down')} disabled={i===s.steps.length-1} press={()=>swap(i,i+1)}><ChevronDown/></IconBtn>
   <IconBtn title={t('删除步骤','Remove step')} press={()=>change({steps:s.steps.filter((_,k)=>k!==i)})}><X/></IconBtn>
  </div>)}
  </div>

 </section>
 <aside className="pane preview-pane">
  <div className="line"><h2><Monitor/>{t('桌面预览','Clock preview')}</h2><Button size="sm" variant={shown?'secondary':'tertiary'} aria-pressed={shown} isDisabled={view.busy==='formal'||view.busy==='test'} onPress={()=>show(!shown)}>
    {shown?<Square/>:<Play/>}{shown?t('结束预览','End preview'):t('实尺寸预览','Actual size')}
   </Button></div>
  <div className="clock-preview"><Face s={s} mode={mode} simulate={!keep} origin={origin}/></div>
  <div className="levels">{tabs.map((a,i)=><button key={i} aria-pressed={mode===(i?i:-1)} onClick={()=>setMode(i?i:-1)}><i/>{a}</button>)}</div>
  <div className="thresholds">
   <div><span>{t('临近 ≤','Soon ≤')}</span><Period value={s.soonBefore} set={v=>change({soonBefore:v})} label={t('临近时间','Soon threshold')}/></div>
   <div><span>{t('紧急 ≤','Urgent ≤')}</span><Period value={s.urgentBefore} set={v=>change({urgentBefore:v})} label={t('紧急时间','Urgent threshold')}/></div>
  </div>
  {invalid?<p className="text-danger text-small" role="alert">{t('临近时间要大于紧急时间。','Soon must start before Urgent.')}</p>:
   <p className="hint">{t('按剩余时间变色，播报时间在「提醒文案」设置。','Colors follow time left. Set speech times in Reminders.')}</p>}
  <div className="rule size-rule"/>
  <div className="line"><h3>{t('时钟大小','Clock size')}</h3><span className="hint tabular-nums">{scale}% · {Math.round(width)} × {Math.round(width*280/552)}</span></div>
  <Scale label={t('时钟大小','Clock size')} value={scale} min={45} max={165} change={v=>{change({scale:v/100});if(view.busy!=='formal'&&view.busy!=='test')show(true)}}/>
  <p className="hint size-hint">{shown?t('正在桌面试放，按 Esc 结束预览。','Previewing on desktop. Press Esc to exit.'):t('拖动滑块，在桌面查看实际大小。','Drag to see the actual size on your desktop.')}</p>
  <div className="line"><h3>{t('固定位置和大小','Lock size and position')}</h3><Toggle title={t('固定位置和大小','Lock size and position')} checked={s.locked} update={v=>change({locked:v})}/></div>
  <div className="guide"><MousePointer2 size={17}/><div><b>{t('停留 3 秒后可操作','Hover for 3 seconds to interact')}</b>
   <p>{t('拖动跨屏，滚轮缩放，双击编辑，右键打开菜单。移开鼠标立即恢复穿透。','Drag, scroll to resize or right-click for actions. Move away to restore click-through.')}</p></div></div>
 </aside></div>
}
function Speech({s,change,play,view,error}:PageProps){
 const [edited,mark]=useState(false)
 const [text,write]=useState(()=>s.voice.startsWith('en')?'Pay attention! Check the attachments and submit now!':'注意！只剩十分钟了，赶快检查附件，然后提交！')
 const script=useRef<HTMLTextAreaElement>(null)
 function update(text:string){write(text);mark(true)}
 const all=voices()
 const selected=all.find(v=>v.id===s.voice)
 return <div className="columns"><section className="pane">
  <Heading title={t('离线语音','Offline voice')} action={<Chip variant="soft" size="sm" color={view.voiceReady?'success':'danger'}>{view.voiceReady?'ZipVoice Distill':t('语音包缺失','Missing voice pack')}</Chip>} desc={view.voiceReady?t('先听样音，点击对应行选择提醒用的声音。','Play a sample, then select a row to use that voice.'):t('请将完整的 ZipVoice 文件夹放在主程序旁，再重新打开应用。','Keep the complete ZipVoice folder beside the app and reopen it.')}/>
  {all.map(v=><div className={'voice-row '+(v.id===s.voice?'chosen':'')} key={v.id}>
   <button className="voice-select" aria-pressed={v.id===s.voice} onClick={()=>{change({voice:v.id});if(!edited)write(v.id.startsWith('en')?'Pay attention! Check the attachments and submit now!':'注意！只剩十分钟了，赶快检查附件，然后提交！')}}>
    <span className="wave">{[7,16,24,13,19,9].map((h,i)=><i key={i} style={{height:h}}/>)}</span>
    <span><b>{v.label}</b><small>{v.gender}</small></span>{v.id===s.voice&&<CircleCheck className="text-accent" size={18}/>}
   </button>
   <Button variant="tertiary" size="sm" isDisabled={!!view.busy} onPress={()=>play('sample','','',v.id)}><Play/>{t('样音','Play')}</Button>
  </div>)}
  <div className="line mt-7"><div><h3>{t('提醒静音','Mute reminders')}</h3><p className="hint">{t('关闭语音和警报音，仍保留视觉提醒。','Silence speech and alarm sounds. Visual alerts stay on.')}</p></div><Toggle title={t('提醒静音','Mute reminders')} checked={s.muted} update={v=>change({muted:v})}/></div>
 </section><aside className="pane preview-pane speech-panel">
 <h2><Headphones/>{t('试听自己的文案','Try your own script')}</h2>
 <div className="line script-info"><span className="hint">{selected?.gender} · {selected?.label}</span><span className="subnote tabular-nums">{text.length} / 300</span></div>
 <TextArea ref={script} className="w-full" value={text} rows={3} maxLength={300} aria-label={t('试听内容','Sample text')} onChange={e=>update(e.target.value)}/>
 <PauseTools field={()=>script.current} update={update} error={error}/>
 <p className="subnote">{t('可直接修改标记中的数字，停顿范围为 0–5 秒。','Edit the number in a pause tag to set 0–5 seconds.')}</p>
 <SpeechRhythm s={s} change={change}/>
 <Button className="w-full" variant="primary" isDisabled={!!view.busy||!text.trim()} onPress={()=>play('line','',text)}><Volume2/>{t('生成并试听','Generate & play')}</Button>
 <p className="subnote speech-note">{t('本机离线合成，重复内容会复用缓存。静音时也可试听。','Generated and cached on this PC. Previews play even when muted.')}</p>
 </aside></div>
}
function AlarmSettings(props:PageProps&{working:boolean,setWorking:(v:boolean)=>void,test:(level?:AlertLevel)=>void}){
 const {s,change,view,working,test}=props
 const [level,selectLevel]=useState<AlertLevel>('urgent')
 const phrase=s.perStatePhrases?dismissalValues(s)[alertLevels.indexOf(level)]:s.phrase
 const count=view.screens
 return <div className={'columns alarm-page'+(s.perStatePhrases?' per-state':'')}><section className="pane alarm-settings">
 <Heading title={t('全屏警报','Full-screen alert')} desc={t('每次提醒播报结束后，在所有屏幕上同步警示。','After each spoken reminder, alert on every display.')}/>
 <div className="line"><h3>{t('开启全屏警报','Enable full-screen alerts')}</h3><Toggle title={t('开启全屏警报','Enable full-screen alerts')} checked={s.strong} update={v=>change({strong:v})}/></div>
 <div className="rule"/>
 <PhraseFields s={s} change={change} select={selectLevel}/>
 <div className="rule"/>
 <div className="line"><div><h3>{t('红光闪烁','Pulsing red lights')}</h3><p className="hint">{t('关闭后保持半透明常亮。','Turn off for a steady translucent red overlay.')}</p></div>
 <Toggle title={t('红光闪烁','Pulsing red lights')} checked={s.pulse} update={v=>change({pulse:v})}/></div>
 <div className="rule"/>
 <AlarmSound {...props}/>
 <div className="line"><h3>{t('警报音量','Alarm volume')}</h3><span className="tabular-nums">{s.volume}%</span></div>
 <Scale label={t('警报音量','Alarm volume')} min={0} max={100} value={s.volume} change={v=>change({volume:v})}/>
 </section><aside className="pane preview-pane">
 <div className="line"><h2><ShieldAlert/>{t('现场演练','Live test')}</h2><Chip size="sm">{t(count+' 块屏幕',count+' displays')}</Chip></div>
 <div className={'mini-scene '+(s.pulse?'flash':'')}>
 <div className="mock-desktop"><i/><i/><i/><i/><i/></div>
 <div className="mini-lights"/><div className="mini-alert"><Radio size={22}/><b>{s.plan.title}</b><small>{current(s).step}</small></div>
 </div>
 <div className="runbook">{[t('离线播报','Speech'),t('红光警报','Red alert'),t('输入解除','Type to clear')].map((a,i)=><span key={i}>{i>0&&<ChevronRight size={14}/>}{a}</span>)}</div>
 {s.perStatePhrases&&<TestLevel s={s} level={level} select={selectLevel} phrase={phrase}/>}
 <p className="hint my-5">{s.muted?t('静音已开启。本次仅测试画面和文字解除。','Muted. This test checks visuals and dismissal only.'):t('测试将播放语音，随后覆盖全部屏幕和任务栏。请先调低音量。','The test plays speech, then covers all displays and taskbars. Start at low volume.')}</p>
 <Button className="w-full" variant="danger-soft" isDisabled={working||!!view.busy||!validPhrase(phrase)} onPress={()=>test(s.perStatePhrases?level:undefined)}><Scan/>{t('测试完整流程','Test full sequence')}</Button>
 <p className="hint text-center mt-3">{t('正式警报须输入完整文字。重启后会恢复未解除的警报。','Live alerts require the exact phrase. Unconfirmed alerts resume after restart.')}</p>
 </aside></div>
}

type EventDraft={data:Settings,base:Settings,retimed:boolean}
function Workspace({view,cache}:{view:AppView,cache:Map<number,EventDraft>}){
 const {id:eventId}=view.saved
 const [s,set]=useState(()=>cache.get(eventId)?.data??view.saved.settings)
 const [page,nav]=useState(0)
 useEffect(()=>{
  if((page===1||page===2)&&view.voiceReady)void call('warm_voice').catch(()=>{})
 },[page,view.voiceReady])
 const [retimed,setRetimed]=useState(()=>cache.get(eventId)?.retimed??false)
 const [notice,error]=useState('')
 const [info,tell]=useState('')
 const [pending,setPending]=useState(false)
 const [working,setWorking]=useState(false)
 const previous=useRef(cache.get(eventId)?.base??view.saved.settings)
 useLayoutEffect(()=>{
   cache.set(eventId,{data:s,base:view.saved.settings,retimed})
 },[cache,eventId,s,retimed,view.saved.settings])
 const drafts=new Map(Array.from(cache,([id,draft])=>[id,draft.data] as const))
 drafts.set(eventId,s)
 async function manage(action:'select'|'add'|'remove',id?:number){
   if(working||pending)return
   setPending(true);error('')
   try{
     await call('manage_event',{action,eventId:id})
     if(action==='remove'&&id!==undefined)cache.delete(id)
   }catch(err){error(String(err))}
   finally{setPending(false)}
 }
 const running=view.saved.running
 const keep=running&&!retimed
 const settings=view.saved.settings
 useEffect(()=>{
  const prior=previous.current
  if(prior===settings)return
  previous.current=settings
  set(old=>{
    const fresh={...old}
    for(const k of ['scale','muted','locked','steps','alarmSound'] as const){
     if(JSON.stringify(prior[k])!==JSON.stringify(settings[k])&&JSON.stringify(prior[k])===JSON.stringify(old[k]))Object.assign(fresh,{[k]:settings[k]})
    }
    return fresh
  })
 },[settings])
 useEffect(()=>on<string>('notice',error),[])
 useEffect(()=>{if(info){const id=setTimeout(()=>tell(''),3000);return()=>clearTimeout(id)}},[info])
 function change(p:Partial<Settings>){
   if('duration' in p||'byDuration' in p||p.plan&&p.plan.deadline!==s.plan.deadline)setRetimed(true)
   set(old=>({...old,...p}));error('');tell('')
 }
 function draft(){
  const plan={...s.plan}
  if(!keep){plan.startedAt=Date.now();if(s.byDuration)plan.deadline=plan.startedAt+s.duration*1000}
  return {...s,plan,steps:s.steps.filter(a=>a.text.trim()),phrase:s.phrase.trim(),
    phrasesByState:s.phrasesByState?s.phrasesByState.map(x=>x.trim()) as Settings['phrasesByState']:null}
 }
 async function save(start:boolean){
  const data=draft()
  if(data.strong&&!(data.perStatePhrases?dismissalValues(data):[data.phrase]).every(validPhrase)){
    nav(3);error(t('请检查解除文字的长度和格式。','Check the dismissal phrase length and format.'));return
  }
  setPending(true);error('')
  try{await call('persist',{settings:data,start,keep,eventId});setRetimed(false);set(data);tell(t('设置已保存','Saved'))}
  catch(err){error(String(err))}finally{setPending(false)}
 }
 function play(kind:string,id='',text='',voice=s.voice,testLevel?:AlertLevel){
  error('');tell('')
  void call('preview',{settings:{...draft(),voice},kind,id,text,keep,testLevel}).catch(e=>error(String(e)))
 }
 const menu=[{label:t('倒计时','Countdown'),icon:Clock3},{label:t('提醒文案','Reminders'),icon:MessageSquareText},{label:t('离线语音','Offline voice'),icon:AudioLines},{label:t('全屏警报','Screen alert'),icon:BellRing}]
 const props={s,view,change,play,error,keep,working:working||pending,setWorking,test:(level?:AlertLevel)=>play('test','','',s.voice,level)}
 const Page=[Timing,CardEditor,Speech,AlarmSettings][page]
 return <div className="app bg-background text-foreground">
  <div className="chrome" data-tauri-drag-region="">
   <div className="brand" data-tauri-drag-region=""><img src="/mark.ico" alt=""/><b>{t('迫在眉睫','OnTheBrinkOfDisaster')}</b></div>
   <div className="system"><button aria-label={t('最小化','Minimize')} onClick={()=>win?.minimize()}><Minus/></button><button aria-label={t('最大化','Maximize')} onClick={()=>win?.toggleMaximize()}><Square/></button><button aria-label={t('隐藏到托盘','Hide to tray')} title={t('隐藏到托盘，右键托盘图标可退出','Hide to tray. Right-click the tray icon to quit.')} onClick={()=>act('close')}><X/></button></div>
  </div>
  <div className="layout">
  <nav>
   <EventSwitcher view={view} drafts={drafts} disabled={working||pending||!!view.busy}
    select={id=>void manage('select',id)} add={()=>void manage('add')} remove={id=>void manage('remove',id)}/>
   {menu.map((item,i)=><button key={i} disabled={working} aria-current={i===page?'page':undefined} onClick={()=>{nav(i);error('')}}>
    {i===page&&<motion.div layoutId="selected" className="nav-mark" transition={{duration:.2}}/>}
    <item.icon/>{item.label}</button>)}
    <div className="flex-1"/>
    <button className="lang" onClick={()=>{error('');tell('');void call('set_language',{language:en?'zh':'en'}).catch(err=>error(String(err)))}}><Languages/>{t('English','简体中文')}</button>
    <div className="version">OnTheBrinkOfDisaster<br/>v2.5.1</div>
  </nav>
  <main><motion.div key={page} initial={{opacity:.55,y:3}} animate={{opacity:1,y:0}} transition={{duration:.16}} className="page bg-surface"><Page {...props}/></motion.div>
   <footer className="actions">
    {view.busy?<><span className="status"><AudioLines/>{view.busy==='test'?t('正在演练','Testing'):view.busy==='formal'?t('正在提醒','Reminder active'):t('正在准备或播放声音…','Preparing or playing audio…')}</span>{view.busy!=='formal'&&<Button variant="secondary" onPress={()=>call('stop_preview')}><Square/>{t('停止','Stop')}</Button>}</>:
    <><div className={'status '+(notice?'text-danger':'')} role="status" title={notice}>{!notice&&<AlarmClock/>}<span>{notice||info||(keep?(view.nextAt?t('下次提醒','Next reminder')+' · '+datePart(view.nextAt)+' '+displayTime(view.nextAt):t('已超时，等待确认','Overdue · awaiting confirmation')):running?t('将按新时间重新计时','Timer will restart'):t('开始后，时钟将置顶显示在桌面。','The clock stays on top when started.'))}</span></div>
    {running?<Button variant="danger-soft" onPress={()=>void act('complete',undefined,eventId).catch(err=>error(String(err)))}>{t('结束计时','Finish')}</Button>:<Button variant="secondary" isDisabled={pending||working} onPress={()=>save(false)}>{t('保存设置','Save settings')}</Button>}
    <Button isDisabled={pending||working} onPress={()=>save(true)}>{running?<Check/>:<Play/>}{keep?t('应用更改','Apply changes'):running?t('重新开始','Restart'):t('开始倒计时','Start countdown')}</Button></>}
   </footer>
  </main></div>
 </div>
}
export function Editor(){
 const view=useView()
 const cache=useRef(new Map<number,EventDraft>())
 return view?<Workspace key={view.saved.id} view={view} cache={cache.current}/>:null
}
