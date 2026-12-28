import assert from 'node:assert/strict'
import test from 'node:test'
import {phraseWeight,validPhrase} from './phrase.ts'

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
