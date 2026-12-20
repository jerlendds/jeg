import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { scan, hex, format, hsv, rgb } from './colors.js';
const sample = '😀é "#fff" #AbC8 #012345 #11223344 RGB(100%,0%,0%) rgba(0,0,0,0.5) hsl(.5turn 100% 50% / 50%) hsla(120, 100%, 50%, 1)';
const found = scan(sample, 17);
assert.deepEqual(found.map(m => hex(m.color)),['#ffffffff','#aabbcc88','#012345ff','#11223344','#ff0000ff','#00000080','#00ffff80','#00ff00ff']);
for (const m of found) {
  assert.equal(Buffer.from(sample).subarray(m.start-17,m.end-17).toString(),m.raw);
  assert.equal(hex(rgb(...hsv(m.color))),hex(m.color));
  assert.equal(hex(scan(format(m.raw,hsv(m.color)))[0].color),hex(m.color));
}
assert.equal(scan('notrgb(1,2,3) #abcdz #abc1234 #ab rgb(1 2 3 4) hsla(2,3,4) rgb(1,2,)').length,0);
assert.equal(scan(' #fff'.repeat(600)).length,512);

assert.equal(scan("rgb(1, 2,3) #fff")[0].start, Buffer.byteLength("rgb(1, 2,3) "));
const kit = readFileSync(new URL('../api/gpui-kit.js',import.meta.url),'utf8')
  .split('\n').filter(l=>!l.includes('from "@jeg/') && !l.includes('export { RowHeights')).join('\n');
const moduleURL = s=>'data:text/javascript;base64,'+Buffer.from(s).toString('base64');
const source = readFileSync(new URL('./main.js',import.meta.url),'utf8')
  .replace('"gpui-kit"',JSON.stringify(moduleURL(kit)))
  .replace('import { commands, openOverlay, closeOverlay, props } from "jeg";','const { commands, openOverlay, closeOverlay, props } = globalThis.mock;')
  .replace('./colors.js',new URL('./colors.js',import.meta.url).href);
const markdown = '🎨 CSS example\n```css\n.a {\n  color: #ffffff;\n}\n```';
const start = 10 + Buffer.byteLength(markdown.slice(0,markdown.indexOf('#')));
const jobs=[], calls=[];
const cx = {visible:true,notify(){},task:f=>jobs.push(f),after:(_,f)=>jobs.push(f)};
globalThis.mock = {props:()=>({overlay:"popup-1"}),
  async openOverlay(args){calls.push({name:"overlay.open",args});return "popup-1";},
  async closeOverlay(id){calls.push({name:"overlay.close",id});},commands:{async call(name,args){
  calls.push({name,args});
  return {ok:true,value:{editor:'1',version:2,start:10,text:markdown}};
}}};
const Picker=(await import(moduleURL(source))).default;
const bg=new Picker();
bg.init({editorBackground:true},cx);
const step=async()=>{ jobs.shift()(cx); await Promise.resolve(); };
await step(); await step();
assert.equal(calls[1].name,'editor.decorate');
assert.deepEqual(calls[1].args.swatches,[{offset:start,end:start+7,color:'#ffffffff'}]);
await step();
assert.equal(jobs.length,0);
bg.onCommand({command:"editor.changed",args:{reason:"active",editor:"1"}},cx);
bg.onCommand({command:"editor.changed",args:{reason:"closed",editor:"2"}},cx);
assert.equal(jobs.length,0);
bg.onCommand({command:'editor.swatch', args:{editor:'1',version:2,index:0,offset:start,x:50,y:60}},cx);
const popup = calls.find(call=>call.name==='overlay.open');
assert.equal(popup.args.kind,"popup");
assert.deepEqual(popup.args.at,[50,70]);
assert.equal(popup.args.props.match.raw,'#ffffff');
const picker=new Picker();
picker.init(popup.args.props,cx);
const tree=picker.render();
assert.ok(JSON.stringify(tree).length<256*1024);
tree.items[1].items[0].events.mouse_down({localX:272,localY:0},cx);
picker.render().items[2].items[2].click({},cx);
assert.deepEqual(calls.at(-1),{name:'editor.replace',args:{editor:'1',version:2,start,end:start+7,text:'#ff0000'}});
console.log('CSS in fenced Markdown, color parsing, UTF-8 offsets, round trips, swatch click, GPUI tree and replacement passed.');

await Promise.resolve();
await step();
assert.deepEqual(calls.at(-1),{name:"overlay.close",id:"popup-1"});
assert.equal(jobs.length,0);
assert.equal(format("RGB(50%,0%,0%)",[120,1,1,1]),"RGB(0%, 100%, 0%)");
assert.equal(format("hsl(.5turn 100% 50% / 10%)",[180,1,1,.5]),"hsl(0.5turn 100% 50% / 50%)");
const readonly = new Picker();
readonly.init({...popup.args.props,readOnly:true},cx);
const before = calls.length;
readonly.save(cx);
assert.equal(calls.length,before);
readonly.render().items[2].items[1].click({},cx);
assert.deepEqual(calls.at(-1),{name:"overlay.close",id:"popup-1"});
