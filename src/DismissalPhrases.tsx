import {Input} from '@heroui/react'
import {Toggle,type PageProps} from './Controls'
import {alertLabel,alertLevels,duration,t,type AlertLevel,type AlertPhrases,type Settings} from './model'

type Selector={s:Settings,select:(level:AlertLevel)=>void}

export function dismissalValues(s:Settings):AlertPhrases{
 return s.phrasesByState??[s.phrase,s.phrase,s.phrase,s.phrase]
}

export function validPhrase(text:string){
 const value=text.trim()
 return value.length>0&&Array.from(value).length<=80&&!/[\r\n\t\u0085\u2028\u2029]/.test(value)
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
      <Input id={'phrase-'+level} maxLength={80} className="w-full" autoComplete="off"
        aria-label={alertLabel(level)+t('解除文字',' dismissal phrase')}
        aria-invalid={!validPhrase(values[i])} placeholder={t('输入解除文字','Enter a phrase')}
        value={values[i]} onFocus={()=>select(level)} onChange={e=>update(i,e.target.value)}/>
    </div>)}
  </div>:<Input className="w-full" id="phrase" maxLength={80} autoComplete="off" aria-label={t('解除文字','Dismissal phrase')}
    aria-invalid={!validPhrase(s.phrase)} value={s.phrase} onChange={e=>change({phrase:e.target.value})}/>}
  {invalid?<p role="alert" className="phrase-error">{t('每条需填写 1 到 80 个字，不能包含换行或制表符。','Use 1–80 characters per phrase, without line breaks or tabs.')}</p>:
   !s.perStatePhrases&&<p className="hint mt-2">{t('所有状态使用同一句话。在任意屏幕输入并回车即可解除。','Use one phrase for all statuses. Type it and press Enter on any screen.')}</p>}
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
