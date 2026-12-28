import assert from 'node:assert/strict'
import test from 'node:test'
import {comparePhrase,phraseWeight,validPhrase} from './phrase.ts'

test('weighted phrase boundaries and mixed Han text',()=>{
 for(const [text,length,ok] of [
   ['字'.repeat(14)+'a',29,false],['字'.repeat(15),30,true],['𠀀'.repeat(15),30,true],
   ['a'.repeat(29)+' ',29,false],['a'.repeat(30),30,true],['字'.repeat(14)+'A1',30,true],
   ['字'.repeat(80),160,true],['字'.repeat(81),162,false],['中文\n'+'A'.repeat(30),35,false]
 ]){
   assert.equal(phraseWeight(text),length)
   assert.equal(validPhrase(text),ok)
 }
})

test('dismissal shows the first difference without replacing the entire phrase',()=>{
 const target='字'.repeat(70)+'，AI 30。'
 const same=comparePhrase(target,' '+'字'.repeat(70)+',ＡＩ　３０. ')
 assert.equal(same.expected.length,77)
 assert.equal(same.match,true)
 assert.equal(comparePhrase(target,target).match,true)
 const diff=comparePhrase(target,target.replace('AI','Ai'))
 assert.deepEqual([diff.index,diff.start,diff.end,diff.typed[diff.index]],[72,72,73,'i'])
 const prefix=comparePhrase(target,target.slice(0,-1))
 assert.deepEqual([prefix.prefix,prefix.index,prefix.start,prefix.end],[true,76,76,76])
 const extra=comparePhrase(target,target+'多')
 assert.deepEqual([extra.extra,extra.start,extra.end],[true,77,78])
})
test('missing, extra, whitespace and supplementary characters have correct caret offsets',()=>{
 for(const [value,kind,start,end] of [['𠀀乙','missing',2,2],['𠀀甲丙乙','extra',3,4],['𠀀 甲乙','extra',2,3]]){
  const result=comparePhrase('𠀀甲乙',value)
  assert.deepEqual([result[kind],result.start,result.end],[true,start,end])
 }
 const diff=comparePhrase('𠀀甲乙',' 𠀀𠀀乙')
 assert.deepEqual([diff.index,diff.start,diff.end],[1,3,5])
 assert.equal(comparePhrase('甲乙','甲乙。').match,false)
})
