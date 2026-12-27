import {Button,Slider,Switch} from '@heroui/react'
import {type ReactNode} from 'react'
import {en,t,units,type Settings,type AppView} from './model'
import {useState} from 'react'

export function Period({value,set,label,limit=999*86400}:{value:number,set:(v:number)=>void,label:string,limit?:number}){
 const [preferred,choose]=useState(()=>units.find(u=>value%u.n===0)?.n||1)
 const unit=value%preferred===0?preferred:1
 const n=value/unit
 return <div className="period">
  <input type="number" aria-label={label} min={1} max={Math.floor(limit/unit)} value={n||''} onFocus={e=>e.target.select()}
   onChange={e=>set(Math.min(999*86400,Math.max(1,Math.floor(Number(e.target.value)))*unit))}/>
  <select aria-label={label+t('单位',' unit')} value={unit} onChange={e=>{const v=Number(e.target.value);choose(v);set(Math.min(999*86400,n*v))}}>
   {units.map((u,i)=><option key={u.n} value={u.n} disabled={u.n>limit}>{en?['d','hr','min','sec'][i]:u.t}</option>)}
  </select>
 </div>
}

export type PageProps={
 s:Settings,view:AppView,change:(v:Partial<Settings>)=>void,play:(kind:string,id?:string,text?:string,voice?:string)=>void,
 error:(text:string)=>void,keep:boolean
}
export function Toggle({title,checked,update}:{title:string,checked:boolean,update:(n:boolean)=>void}){
 return <Switch aria-label={title} isSelected={checked} onChange={update} size="sm"><Switch.Content><Switch.Control><Switch.Thumb/></Switch.Control></Switch.Content></Switch>
}
export function Scale({label,value,min,max,step=1,change}:{label:string,value:number,min:number,max:number,step?:number,change:(v:number)=>void}){
 return <Slider aria-label={label} className="range" value={value} minValue={min} maxValue={max} step={step} onChange={x=>change(Number(x))}><Slider.Track><Slider.Fill/><Slider.Thumb/></Slider.Track></Slider>
}
export function IconBtn({title,press,children,disabled=false}:{title:string,press:()=>void,children:ReactNode,disabled?:boolean}){
 return <Button className="iconbtn" isIconOnly isDisabled={disabled} aria-label={title} onPress={press} variant="ghost" size="sm">{children}</Button>
}
export function Heading({title,desc,action}:{title:string,desc:string,action?:ReactNode}){
 return <div className="heading"><div className="line"><h1>{title}</h1>{action}</div><p>{desc}</p></div>
}
