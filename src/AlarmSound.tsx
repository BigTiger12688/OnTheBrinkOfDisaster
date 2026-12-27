import {useEffect,useRef,useState} from 'react'
import {AlertDialog,Button,ListBox,Select} from '@heroui/react'
import {AudioLines,FolderOpen,Play,Trash2} from 'lucide-react'
import type {PageProps} from './Controls'
import {alarmPayload} from './encodeAlarm'
import {call,t} from './model'

type Sound={id:string,name:string,durationMs:number}
const key=(id:string)=>id||'builtin'
const label=(item:Sound)=>item.id?item.name:t('Alert · 内置','Alert · Built-in')

function importError(e:unknown){
 if(!(e instanceof Error))return String(e)
 switch(e.message){
  case 'size':return t('请选择不超过 96 MB 的音频文件。','Choose an audio file up to 96 MB.')
  case 'length':return t('警报音效最长为 10 分钟。','The sound must be 10 minutes or shorter.')
  case 'name':return t('文件名过长，请缩短后重试。','Shorten the filename and try again.')
  default:return t('无法读取这段音频，请尝试有效的 MP3 或 WAV 文件。','Cannot read this audio. Try a valid MP3 or WAV file.')
 }
}

export function AlarmSound({s,change,play,view,error,working,setWorking}:PageProps&{working:boolean,setWorking:(v:boolean)=>void}){
 const file=useRef<HTMLInputElement>(null)
 const [sounds,update]=useState<Sound[]>([])
 useEffect(()=>{
  let mounted=true
  call<Sound[]>('alarm_sounds').then(items=>{
    if(!mounted)return
    update(items)
    if(s.alarmSound&&!items.some(x=>x.id===s.alarmSound)){
      change({alarmSound:''})
      error(t('原音效已丢失，已选用内置音。可重新导入。','Sound missing. Built-in alert selected. You can import it again.'))
    }
  }).catch(e=>{if(mounted)error(String(e))})
  return ()=>{mounted=false}
 },[])
 const sound=sounds.find(x=>x.id===s.alarmSound)
 const disabled=working||!!view.busy
 const name=sound?label(sound):''
 const duration=sound?(sound.durationMs/1000).toFixed(2):''
 async function add(input:HTMLInputElement){
  const selected=input.files?.[0]
  input.value=''
  if(!selected)return
  error('')
  setWorking(true)
  try {
   const payload=await alarmPayload(selected)
   const added=await call<Sound>('import_alarm_sound',payload)
   update(items=>[...items.filter(x=>x.id!==added.id),added].sort((a,b)=>Number(!!a.id)-Number(!!b.id)||a.name.localeCompare(b.name)))
   change({alarmSound:added.id})
  }catch(e){error(importError(e))}
  finally{setWorking(false)}
 }
 async function remove(id:string){
  setWorking(true)
  try {
   await call('remove_alarm_sound',{id})
   update(items=>items.filter(x=>x.id!==id))
   const saved=view.saved.settings.alarmSound
   change({alarmSound:sounds.some(x=>x.id===saved&&x.id!==id)?saved:''})
  }catch(e){error(String(e))}
  finally{setWorking(false)}
 }
 return <>
  <div className="line mb-2">
   <h3 id="siren-label">{t('警报音效','Alarm sound')}</h3>
   <input hidden ref={file} type="file" accept=".mp3,.wav,.m4a,.ogg,.flac,.aac,.opus,.webm,audio/*" onChange={e=>void add(e.currentTarget)}/>
   <Button size="sm" variant="primary" className="sound-import" isDisabled={disabled} onPress={()=>file.current?.click()}>
    <FolderOpen/>{working?t('处理中…','Working…'):t('导入音效','Import audio')}
   </Button>
  </div>
  <div className="siren-row">
   <Select aria-labelledby="siren-label" value={key(s.alarmSound)} isDisabled={disabled||!sounds.length}
     onChange={id=>{if(id!=null)change({alarmSound:id==='builtin'?'':String(id)})}}>
     <Select.Trigger><AudioLines size={17} aria-hidden/><Select.Value>{()=> <span title={name}>{name}</span>}</Select.Value><Select.Indicator/></Select.Trigger>
     <Select.Popover className="alarm-options"><ListBox>
      {sounds.map(item=><ListBox.Item key={key(item.id)} id={key(item.id)} textValue={label(item)}>
        <span className="truncate" title={label(item)}>{label(item)}</span><ListBox.ItemIndicator/>
      </ListBox.Item>)}
     </ListBox></Select.Popover>
   </Select>
   <Button variant="secondary" isDisabled={disabled||!s.volume||!sound} onPress={()=>play('siren')}><Play/>{t('试听','Preview')}</Button>
   {sound?.id&&<AlertDialog>
    <Button isIconOnly className="sound-remove" variant="ghost" isDisabled={disabled} aria-label={t('移除音效','Remove sound')}><Trash2><title>{t('移除音效','Remove sound')}</title></Trash2></Button>
    <AlertDialog.Backdrop><AlertDialog.Container>
     <AlertDialog.Dialog className="sm:max-w-[400px]">
      <AlertDialog.Header><AlertDialog.Heading>{t('移除这段音效？','Remove this sound?')}</AlertDialog.Heading></AlertDialog.Header>
      <AlertDialog.Body>
       <p className="break-all">{name}</p>
       <p>{t('只移除软件内的副本，原文件会保留。','Only the local copy in the app will be removed. The original file stays intact.')}</p>
       {sound.id===view.saved.settings.alarmSound&&<p>{t('当前警报音将立即恢复为内置 Alert。','The alarm will immediately switch back to the built-in Alert.')}</p>}
      </AlertDialog.Body>
      <AlertDialog.Footer><Button slot="close" variant="tertiary">{t('取消','Cancel')}</Button><Button slot="close" variant="danger" onPress={()=>void remove(sound.id)}>{t('移除','Remove')}</Button></AlertDialog.Footer>
     </AlertDialog.Dialog>
    </AlertDialog.Container></AlertDialog.Backdrop>
   </AlertDialog>}
  </div>
  <p className="hint sound-hint">{!s.volume?t('调高音量后可试听','Raise the volume to preview'):sound?t('时长 '+duration+' 秒 · 警报时循环播放','Duration '+duration+' s · Loops during alerts'):' '}</p>
 </>
}
