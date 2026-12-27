import {useEffect,useRef,useState} from 'react'
import {Card,Button,Chip,Input,TextArea} from '@heroui/react'
import {AlarmClock,Braces,Check,CornerDownLeft,FileText,Plus,Repeat2,Trash2,Volume2,X} from 'lucide-react'
import {builtin,englishVars,call,duration,en,stepVars,t,type Result,type Reminder} from './model'
import {Heading,IconBtn,Period,type PageProps} from './Controls'
import {insertAtCursor,PauseTools} from './SpeechTools'
import {referenceCounts,renameReferences} from './scriptTokens'

type CardPreview={line:Result,remaining:number[]}
function timesLabel(times:number[],global:boolean){
 const list=times.slice(0,4).map(duration).join(t('、',', '))+(times.length>4?'…':'')
 return global?t('开始后每隔固定时间提醒，预计剩余 '+list+'。重合时优先阶段提醒。','From start, at '+list+' left. Stage reminders take priority on ties.'):
  t('剩余 '+list+' 时提醒','Remind with '+list+' left')
}

function VariableRow({name,value,rename,edit,remove,insert,count}:{name:string,value:string,rename:(key:string)=>boolean,edit:(v:string)=>void,remove:()=>void,insert:()=>void,count:number}){
 const [key,setKey]=useState(name)
 return <div className="var-line">
 <div className="line"><Input aria-label={t('变量名','Variable name')} value={key} maxLength={40} onChange={e=>setKey(e.target.value)} onBlur={()=>{if(!rename(key.trim()))setKey(name)}} onKeyDown={e=>{if(e.key==='Enter'&&!e.nativeEvent.isComposing)e.currentTarget.blur()}}/>
 <span className="hint shrink-0">{t('引用 '+count+' 次',count+' uses')}</span>
 <IconBtn title={t('插入文案','Insert')} press={insert}><CornerDownLeft/></IconBtn>
 <IconBtn title={t('删除变量','Remove variable')} press={remove}><X/></IconBtn>
 </div>
 <Input className="w-full" aria-label={t('变量值','Variable value')} placeholder={t('输入值，也可引用 {下一步}','Enter a value or refer to {nextStep}')} value={value} onChange={e=>edit(e.target.value)}/>
 </div>
}
export function CardEditor({s,change,play,error,view,keep}:PageProps){
 const p=s.plan,vars=p.variables,rs=p.reminders
 const [lines,setLines]=useState<CardPreview[]>([])
 const [selected,select]=useState(rs[0]?.id)
 const [ask,confirm]=useState(false)
 const [restore,setRestore]=useState<{p:typeof p,steps:typeof s.steps,voice:string}|null>(null)
 const fields=useRef(new Map<string,HTMLTextAreaElement>())
 const custom=Object.keys(vars),keys=[...(en?englishVars:builtin),...stepVars(s)]
 const counts=referenceCounts([...rs.map(r=>r.template),...Object.values(vars)])
 const card=rs.find(r=>r.id===selected)||rs[0]
 const range=keep||!s.byDuration?(p.deadline-Date.now())/1000:s.duration
 function update(reminders:Reminder[],variables=vars){change({plan:{...p,reminders,variables}})}
 function edit(id:string,patch:Partial<Reminder>){update(rs.map(r=>r.id===id?{...r,...patch}:r))}
 function add(global:boolean){
   let before=-1
   if(!global){
    before=[1800,300,60,120,7200,30,10,5,1].find(n=>n<=range&&!rs.some(r=>r.before===n))||30
    while(rs.some(r=>r.before===before))before+=30
   }
   const id=crypto.randomUUID()
   const next={id,before,interval:global?900:0,template:t('{任务}还剩{剩余时间}，现在先{下一步}！','{remaining} left for {task}. {nextStep} now!')}
   select(id);update([next,...rs])
   requestAnimationFrame(()=>{const el=fields.current.get(id);el?.focus();el?.scrollIntoView({block:'center'})})
 }
 function declare(){
   const base=t('新变量','variable')
   let key=base,i=1
   while(key in vars)key=base+(++i)
   update(rs,{...vars,[key]:''})
   requestAnimationFrame(()=>{const el=document.querySelector<HTMLInputElement>('.var-line:last-child input');el?.focus();el?.select()})
 }
 function rename(old:string,name:string){
   if(name===old)return true
   if(!name||name in vars||[...builtin,...englishVars,...keys].includes(name)||/[{}]/.test(name)){
    error(t('变量名为空、重复或已被占用。','Use a unique, non-empty variable name.'));return false
   }
   const replace=(v:string)=>renameReferences(v,old,name)
   update(rs.map(r=>({...r,template:replace(r.template)})),Object.fromEntries(Object.entries(vars).map(([k,v])=>[k===old?name:k,replace(v)])))
   return true
 }
 function insert(name:string){
   if(!card)return
   insertAtCursor(fields.current.get(card.id),'{'+name+'}',template=>edit(card.id,{template}),error)
 }
 useEffect(()=>{
  let valid=true
  const id=setTimeout(async()=>{
   const plan={...p}
   if(!keep){plan.startedAt=Date.now();if(s.byDuration)plan.deadline=plan.startedAt+s.duration*1000}
   try{
    const results=await call<CardPreview[]>('resolve_cards',{settings:{...s,plan},keep})
    if(en)await Promise.all(results.map(async ({line})=>{if(line.Err)line.Err=await call<string>('translate',{message:line.Err})}))
    if(valid)setLines(results)
   }catch(err){if(valid)setLines(rs.map(()=>({line:{Err:String(err)},remaining:[]})))}
  },120)
  return ()=>{valid=false;clearTimeout(id)}
 },[s,keep,en])
 async function examples(){
  if(restore){change({plan:{...restore.p,deadline:p.deadline,startedAt:p.startedAt},steps:restore.steps,voice:restore.voice});setRestore(null);return}
  if(!ask){confirm(true);return}
  const def=await call<typeof s>('example',{english:en})
  setRestore({p,steps:s.steps,voice:s.voice})
  change({plan:{...def.plan,deadline:p.deadline,startedAt:p.startedAt},steps:def.steps,voice:def.voice})
  select(def.plan.reminders[0].id);confirm(false)
 }
 const label=(r:Reminder)=>r.before===0?t('到点','At deadline'):r.before<0?t('全程间隔','Recurring'):t('提前 '+duration(r.before),duration(r.before)+' before')
 return <div className="columns cards-page">
 <section className="pane">
 <Heading title={t('提醒文案','Reminders')} desc={t('阶段从指定的剩余时间开始，到下一阶段停止。全程间隔从计时开始算起。','Stage repeats end at the next stage. Recurring reminders run from the start.')}/>
 <div className="flex gap-2 mb-4 flex-wrap">
 <Button size="sm" variant="secondary" onPress={()=>add(false)}><Plus/>{t('添加阶段','Add stage')}</Button>
 <Button size="sm" variant="secondary" isDisabled={rs.some(r=>r.before<0)} onPress={()=>add(true)}><Repeat2/>{t('添加全程间隔','Add recurring')}</Button>
 </div>
 {rs.map((r,i)=>{
  const preview=lines[i]?.line
  const times=lines[i]?.remaining
  const global=r.before===-1
  const next=rs.reduce((n,other)=>other.before<r.before?Math.max(n,other.before):n,0)
  const span=r.before-next
  const invalid=!global&&r.interval>0&&r.interval>=span
  const duplicate=rs.some(o=>o.id!==r.id&&o.before===r.before)
  const intervalLimit=global?999*86400:Math.max(0,span-1)
  const nextName=next>0?t('剩余 '+duration(next),'at '+duration(next)+' left'):t('到点','at the deadline')
  return <Card key={r.id} className={'reminder '+(card?.id===r.id?'active':'')} onMouseDown={()=>select(r.id)} onFocus={()=>select(r.id)}>
   <Card.Header><div className="line w-full">
    <Card.Title><Chip size="sm" color={global?'accent':!r.before?'danger':r.before<=s.urgentBefore?'warning':'default'} variant="soft">{label(r)}</Chip></Card.Title>
    <div className="flex gap-1 items-center">
     <Button size="sm" variant="ghost" onPress={()=>play('card',r.id)} isDisabled={!!view.busy||!!preview?.Err}><Volume2/>{t('试听本条','Play')}</Button>
     {!!r.before&&<IconBtn title={t('删除提醒','Remove reminder')} press={()=>update(rs.filter(x=>x.id!==r.id))}><Trash2/></IconBtn>}
    </div>
   </div></Card.Header>
   <Card.Content>
   {r.before!==0&&<div className="schedule-row">
    {!global&&<><span>{t('剩余','When')}</span><Period label={t('提前时间','Lead time')} value={r.before} set={v=>edit(r.id,{before:v})}/>
    <span>{t('时','left')}</span>
    <select aria-label={t('重复方式','Repeat')} value={r.interval?'repeat':'once'} onChange={e=>edit(r.id,{interval:e.target.value==='repeat'?Math.min(300,Math.max(1,Math.floor(span/2))):0})}>
      <option value="once">{t('仅一次','Once')}</option><option value="repeat" disabled={span<2}>{t('每隔','Every')}</option></select></>}
    {global&&<><Repeat2 size={16}/>{t('从开始起，每隔','Repeat every')}</>}
    {r.interval>0&&<Period label={t('重复间隔','Interval')} value={r.interval} limit={intervalLimit} set={v=>edit(r.id,{interval:v})}/>}
   </div>}
   {r.before!==0&&<div className={'timing-note '+(invalid||duplicate?'text-danger':'')} aria-live="polite"><AlarmClock size={14}/><div>
    {duplicate?t('已有相同时间的提醒，请换一个时间。','Another stage already starts at this time.'):
     invalid?<>{t('本阶段只有 '+duration(span)+'，重复间隔要更短。','Choose an interval shorter than this '+duration(span)+' stage.')}
       <button className="inline-fix" onClick={()=>edit(r.id,{interval:0})}>{t('改为仅一次','Switch to once')}</button></>:
     times?.length?<>{timesLabel(times,global)}{!global&&r.interval>0&&t('，'+nextName+'时停止重复。','. Stop repeating '+nextName+'.')}</>:
     times?t('这条提醒在本次倒计时中不会再触发。','No upcoming reminder for this card.'):'…'}
   </div></div>}
   <TextArea aria-label={label(r)+t('文案',' script')} rows={2} className="w-full" value={r.template} ref={el=>{if(el)fields.current.set(r.id,el);else fields.current.delete(r.id)}} onChange={e=>edit(r.id,{template:e.target.value})}/>
   <div className="card-pauses">
    <PauseTools field={()=>fields.current.get(r.id)} update={template=>edit(r.id,{template})} error={error}/>
    <span className="subnote">{t('可手改为 0–5 秒','Edit to set 0–5s')}</span>
   </div>
   <div className={'rendered '+(preview?.Err?'text-danger':'')}><FileText size={14}/><span>{preview?.Err||preview?.Ok||'…'}</span></div>

   </Card.Content>
  </Card>
 })}
 </section>
 <aside className="pane preview-pane">
 <div className="line"><h2><Braces/>{t('自定义变量','Variables')}</h2><Button variant="ghost" size="sm" className="text-accent" aria-label={t('添加变量','Add variable')} onPress={declare}><Plus/>{t('添加','Add')}</Button></div>
 <p className="hint mt-2">{t('改一次，所有引用它的文案都会更新。变量值也能嵌套其他变量。','Edit a value once to update every script. Values can reference other variables.')}</p>
 <div className="vars">{custom.map(k=>{
   const count=counts.get(k)??0
   return <VariableRow key={k} name={k} value={vars[k]} count={count} insert={()=>insert(k)} rename={n=>rename(k,n)} edit={v=>update(rs,{...vars,[k]:v})} remove={()=>{const copy={...vars};delete copy[k];update(rs,copy)}}/>
 })}</div>
 <div className="rule"/>
 <h3>{t('点击插入','Insert into')} · {card&&label(card)}</h3>
 <div className="tokens">{[...custom,...keys].map((name,i)=><button className={i<custom.length?'own':''} key={i} onClick={()=>insert(name)}>{'{'+name+'}'}</button>)}</div>
 <div className="rule"/>
 <Button size="sm" variant="secondary" onPress={examples}>{restore?t('撤销示例','Undo example'):ask?t('确认替换','Replace draft'):t('载入中文示例','Load English example')}</Button>
 {ask&&<><Button size="sm" variant="ghost" onPress={()=>confirm(false)}>{t('取消','Cancel')}</Button><p className="hint mt-2">{t('将替换当前草稿的任务、步骤、变量、音色和提醒。','Replaces the task, steps, variables, voice and scripts in this draft.')}</p></>}
 </aside>
 </div>
}
