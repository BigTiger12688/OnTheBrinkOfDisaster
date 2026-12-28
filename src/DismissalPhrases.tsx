import {Input} from '@heroui/react'
import {phraseWeight,validPhrase} from './phrase'
import {Toggle,type PageProps} from './Controls'
import {alertLabel,alertLevels,duration,t,type AlertLevel,type AlertPhrases,type Settings} from './model'

type Selector={s:Settings,select:(level:AlertLevel)=>void}

export function dismissalValues(s:Settings):AlertPhrases{
 return s.phrasesByState??[s.phrase,s.phrase,s.phrase,s.phrase]
}

function Counter({text}:{text:string}){
 const count=phraseWeight(text)
 return <span className="phrase-count" data-invalid={!validPhrase(text)} aria-live="polite">
  {count<30?t('还差 '+(30-count),(30-count)+' more'):t('计 '+count,count+' pts')}
 </span>
}

function stateRange(s:Settings,level:AlertLevel){
 const soon=duration(s.soonBefore).trim(),urgent=duration(s.urgentBefore).trim()
 switch(level){
  case 'normal':return t('剩余 > '+soon,'Remaining > '+soon)
  case 'soon':return urgent+t(' < 剩余 ≤ ',' < remaining ≤ ')+soon
  case 'urgent':return t('0 秒 < 剩余 ≤ ','0s < remaining ≤ ')+urgent
  case 'overdue':return t('到点及之后','At or after the deadline')
 }
}

export function PhraseFields({s,change,select}:Selector&Pick<PageProps,'change'>){
 const values=dismissalValues(s)
 const invalid=s.perStatePhrases?values.some(x=>!validPhrase(x)):!validPhrase(s.phrase)
 function update(index:number,value:string){
   const next:AlertPhrases=[...values]
   next[index]=value
   change({phrasesByState:next})
 }
 return <div className="dismissal">
  <div className="line">
   <h3>{t('解除文字','Dismissal phrase')}</h3>
   <div className="phrase-mode">
    <span>{t('按状态设置','Customize by status')}</span>
    <Toggle title={t('按状态设置','Customize by status')} checked={s.perStatePhrases}
      update={enabled=>change({perStatePhrases:enabled,phrasesByState:enabled?values:s.phrasesByState})}/>
   </div>
  </div>
  {s.perStatePhrases?<div className="phrase-list">
    {alertLevels.map((level,i)=><div key={level} className="phrase-row">
      <label htmlFor={'phrase-'+level}><i/>{alertLabel(level)}</label>
      <Input id={'phrase-'+level} maxLength={160} className="w-full" autoComplete="off"
        aria-label={alertLabel(level)+t('解除文字',' dismissal phrase')}
        aria-invalid={!validPhrase(values[i])} placeholder={t('输入解除文字','Enter a phrase')}
        value={values[i]} onFocus={()=>select(level)} onChange={e=>update(i,e.target.value)}/>
      <Counter text={values[i]}/>
    </div>)}
  </div>:<div className="phrase-single"><Input className="w-full" id="phrase" maxLength={160} autoComplete="off" aria-label={t('解除文字','Dismissal phrase')}
    aria-invalid={!validPhrase(s.phrase)} value={s.phrase} onChange={e=>change({phrase:e.target.value})}/><Counter text={s.phrase}/></div>}
  <p className={invalid?'phrase-error':'hint mt-2'}>{t('至少计 30，汉字计 2，其他字符计 1。每条最多 80 个字。','Minimum 30 points. Han characters count as 2, others as 1. Up to 80 characters.')}</p>
  {invalid&&<p role="alert" className="phrase-error">{t('请检查标红的内容，不能包含换行或制表符。','Check the highlighted entries. Line breaks and tabs are not allowed.')}</p>}
 </div>
}

export function TestLevel({s,level,select,phrase}:Selector&{level:AlertLevel,phrase:string}){
 const label=t('演练状态','Test status')
 return <section className="test-level">
  <div className="line">
   <h3>{label}</h3><span className="test-range">{stateRange(s,level)}</span>
  </div>
  <div role="group" aria-label={label} className="levels">
   {alertLevels.map(key=><button type="button" key={key} aria-pressed={key===level} onClick={()=>select(key)}>
    <i/>{alertLabel(key)}
   </button>)}
  </div>
  <div className="phrase-preview" aria-live="polite">
    <span>{t('解除文字','Phrase')}</span>
    <b title={phrase.trim()}>{phrase.trim()||t('请填写解除文字','Enter a phrase')}</b>
  </div>
 </section>
}
