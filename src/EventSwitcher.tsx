import {useEffect,useState} from 'react'
import {Button,Popover} from '@heroui/react'
import {Check,ChevronsUpDown,Plus,Trash2} from 'lucide-react'
import {full,left,t,useTime,type AppView,type Settings} from './model'
import './events.css'

type Props={
 view:AppView
 drafts:Map<number,Settings>
 disabled:boolean
 select:(id:number)=>void
 add:()=>void
 remove:(id:number)=>void
}

type Entry={id:number,title:string,running:boolean,deadline:number}

// Mount the timer only while the list is visible. Draft dates do not affect a live clock.
function EventList({events,current,select,remove}:Pick<Props,'select'|'remove'>&{events:Entry[],current:number}){
 const time=useTime()
 const [pending,confirm]=useState<number>()
 return <ul className="event-list">
  {events.map(({id,title,running,deadline})=>{
   const selected=current===id
   const deletable=!running&&events.length>1
   const seconds=left(deadline-time)
   const status=!running?t('未启动','Not started'):seconds>0?t('剩余','Time left'):t('已超时','Overdue')
   if(deletable&&pending===id)return <li key={id} className="event-confirm">
    <strong>{t('确定删除此事件？','Delete this event?')}</strong>
    <p>{title}</p>
    <div>
     <Button size="sm" variant="danger" onPress={()=>remove(id)}>{t('确认删除','Delete')}</Button>
     <Button size="sm" autoFocus variant="secondary" onPress={()=>confirm(undefined)}>{t('取消','Cancel')}</Button>
    </div>
   </li>
   return <li key={id} className="event-row" data-selected={selected}>
    <button type="button" className="event-choice" aria-current={selected||undefined} autoFocus={selected}
     title={title} onClick={()=>select(id)}>
     <span className="event-title">{title}</span>
     <span className="event-state" data-state={!running?'idle':seconds>0?'running':'overdue'}>
      {status}{running&&<span>{full(seconds)}</span>}
     </span>
     {selected&&<Check aria-hidden size={17}/>}
    </button>
    {deletable&&<Button isIconOnly size="sm" variant="ghost" className="event-delete"
     aria-label={t('删除事件 ','Delete event ')+title} onPress={()=>confirm(id)}>
     <Trash2 size={16}/>
    </Button>}
   </li>
  })}
 </ul>
}

export function EventSwitcher({view:{saved},drafts,disabled,select,remove,add}:Props){
 const [open,setOpen]=useState(false)
 useEffect(()=>{if(disabled)setOpen(false)},[disabled])
 const events=[saved,...saved.others].map(({id,settings,running})=>({
  id,running,deadline:settings.plan.deadline,
  title:(drafts.get(id)??settings).plan.title.trim()||t('未命名事件 ','Untitled event ')+id
 }))
 const current=events[0].title
 const count=events.filter(e=>e.running).length
 const summary=t('事件 · '+count+' 运行中','Events · '+count+' active')
 function run(action:()=>void){
  setOpen(false)
  if(!disabled)action()
 }
 return <Popover isOpen={open&&!disabled} onOpenChange={value=>setOpen(value&&!disabled)}>
  <Popover.Trigger className="event-switcher" aria-disabled={disabled} tabIndex={disabled?-1:0} title={current}
   aria-label={t('切换事件，','Switch event, ')+current+' · '+summary}>
   <span>{summary}</span><ChevronsUpDown aria-hidden size={16}/>
   <span className="event-title">{current}</span>
  </Popover.Trigger>
  <Popover.Content className="event-popover" placement="bottom start" offset={6}>
   <Popover.Dialog className="event-panel">
    <div className="event-heading">
     <Popover.Heading>{t('全部事件','All events')} <span>{events.length}</span></Popover.Heading>
     <Button size="sm" variant="secondary" onPress={()=>run(add)}><Plus size={16}/>{t('新增事件','New event')}</Button>
    </div>
    <EventList events={events.sort((a,b)=>a.id-b.id)} current={saved.id}
     select={id=>run(()=>{if(id!==saved.id)select(id)})} remove={id=>run(()=>remove(id))}/>
   </Popover.Dialog>
  </Popover.Content>
 </Popover>
}
