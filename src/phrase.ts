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
