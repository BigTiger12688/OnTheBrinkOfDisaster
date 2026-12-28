// Match config::phrase_weight. Keep the 80-code-point limit for existing phrases.
const han = /[\u3007\u3400-\u4dbf\u4e00-\u9fff\uf900-\ufaff\u{20000}-\u{2a6df}\u{2a700}-\u{2ee5f}\u{2f800}-\u{2fa1f}\u{30000}-\u{3347f}]/u
export function phraseWeight(text:string){
 let total=0
 for(const char of text.trim())total+=han.test(char)?2:1
 return total
}
export function validPhrase(text:string){
 const value=text.trim()
 return phraseWeight(value)>=30&&Array.from(value).length<=80&&!/[\r\n\t\u0085\u2028\u2029]/.test(value)
}

// Match dismissal::comparable. Keep UTF-16 offsets for input.setSelectionRange,
// but count Unicode code points in the prompt, not the editor's weighted units.
function comparisonUnits(text:string){
 return Array.from(text.trim(),ch=>{
  if(ch==='。')return '.'
  if(ch==='\u3000')return ' '
  return ch>='！'&&ch<='～'?String.fromCharCode(ch.charCodeAt(0)-0xfee0):ch
 })
}
export function comparePhrase(phrase:string,text:string){
 const expected=Array.from(phrase.trim()),typed=Array.from(text.trim())
 const a=comparisonUnits(phrase),b=comparisonUnits(text)
 let index=0
 while(index<a.length&&a[index]===b[index])index++
 const match=index===a.length&&index===b.length
 const prefix=index===b.length&&!match
 const missing=prefix||(b.length<a.length&&a[index+1]===b[index]&&!match)
 const extra=!match&&(index===a.length||(b.length>a.length&&b[index+1]===a[index]))
 const start=text.length-text.trimStart().length+typed.slice(0,index).join('').length
 const end=missing?start:start+(typed[index]?.length??0)
 return {expected,typed,index,match,prefix,missing,extra,start,end}
}
