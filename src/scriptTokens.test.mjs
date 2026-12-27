// node --test src/scriptTokens.test.mjs (Node 22.18+)
import assert from 'node:assert/strict'
import test from 'node:test'
import {referenceCounts,renameReferences,insertionRange} from './scriptTokens.ts'

test('rename and count only references, including values of other variables',()=>{
 const texts=['{{称呼}} 和 { 称呼 }，{{{称呼}}}。','{称呼}，{　称呼　} {称呼2}']
 assert.deepEqual([...referenceCounts(texts)],[['称呼',4],['称呼2',1]])
 assert.deepEqual(texts.map(v=>renameReferences(v,'称呼','姓名')),
  ['{{称呼}} 和 { 姓名 }，{{{姓名}}}。','{姓名}，{　姓名　} {称呼2}'])
})

test('unmatched braces preserve surrounding text and replacement names are literal',()=>{
 const draft='}before {x}after}KEEP{ x }}}END{{x}}{'
 assert.equal(referenceCounts([draft]).get('x'),2)
 assert.equal(renameReferences(draft,'x','$&'),'}before {$&}after}KEEP{ $& }}}END{{x}}{')
})

test('caret never splits placeholders, escaped braces or pause markers',()=>{
 for(const token of ['{ 名字 }','{{literal}}','[pause1s]','[ pause 1s]','[停顿0.5秒]',
    '【停顿０．２５秒】','［ＰＡＵＳＥ ２Ｓ］','[pause {gap}s]']){
  const text='🎤'+token+'!'
  const stop=2+token.length
  for(let i=2;i<=stop;i++){
   const expected=i===2?2:stop
   assert.deepEqual(insertionRange(text,i,i),[expected,expected],token)
  }
 }
 assert.deepEqual(insertionRange('{a}xx{b}',1,6),[3,8])
 assert.deepEqual(insertionRange('}text[plain]',2,8),[2,8])
})
