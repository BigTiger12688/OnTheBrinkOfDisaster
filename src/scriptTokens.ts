// Match escaped braces before placeholders, as in rules.rs. For drafts with
// unmatched braces, leave the offending characters and the following text intact.
const braces=/\{\{[^{}]*\}\}|\{\{|\}\}|\{([^{}]*)\}/gu
const key=(body:string|undefined)=>body?.replace(/^\p{White_Space}+|\p{White_Space}+$/gu,'')

export function referenceCounts(texts:string[]){
 const counts=new Map<string,number>()
 for(const text of texts)for(const token of text.matchAll(braces)){
  const name=key(token[1])
  if(name)counts.set(name,(counts.get(name)??0)+1)
 }
 return counts
}

export function renameReferences(text:string,oldName:string,newName:string){
 return text.replace(braces,(raw,body:string|undefined)=>
  key(body)===oldName?raw.replace(oldName,()=>newName):raw)
}

export function insertionRange(text:string,start:number,end:number){
 // Mirror speech_text.rs only for matching. The mapping is one-to-one, so
 // selection offsets and the original spelling (including full-width text) stay intact.
 const normalized=text.replace(/[！-～【】]/g,c=>
  c==='【'?'[':c==='】'?']':String.fromCharCode(c.charCodeAt(0)-0xfee0))
 const pauses=/\[\p{White_Space}*(?:停顿|pause)[^\]\r\n]*\]/giu
 const tokens=[...text.matchAll(braces),...normalized.matchAll(pauses)]
 for(const token of tokens.sort((a,b)=>a.index-b.index)){
  const left=token.index,right=left+token[0].length
  if(start>left&&start<right)start=right
  if(end>left&&end<right)end=right
 }
 return [start,end] as const
}
