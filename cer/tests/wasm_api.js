// WebAssembly JS API on CEr (tests/wasm.rs); the module is a small module with: imports,
// memory + data, a funcref table, globals, i64, traps. Node prints the same.
var B=new Uint8Array([0,97,115,109,1,0,0,0,1,33,7,96,1,127,1,127,96,1,127,0,96,2,127,127,1,127,96,1,126,1,126,96,1,124,1,124,96,0,0,96,0,1,127,2,20,2,3,101,110,118,3,108,111,103,0,1,3,101,110,118,1,103,3,127,0,3,13,12,0,0,2,0,0,1,3,4,5,2,6,0,4,4,1,112,0,2,5,4,1,1,1,4,6,6,1,127,1,65,5,11,7,79,13,3,109,101,109,2,0,1,99,3,1,1,116,1,0,2,99,105,0,3,3,102,105,98,0,4,3,115,117,109,0,5,7,99,97,108,108,76,111,103,0,6,3,98,105,103,0,7,1,102,0,8,4,116,114,97,112,0,9,3,100,105,118,0,10,4,103,114,111,119,0,11,4,108,111,97,100,0,12,9,8,1,0,65,0,11,2,1,2,10,148,1,12,7,0,32,0,32,0,108,11,7,0,65,0,32,0,107,11,9,0,32,1,32,0,17,0,0,11,28,0,32,0,65,2,72,4,127,32,0,5,32,0,65,1,107,16,4,32,0,65,2,107,16,4,106,11,11,33,1,1,127,2,64,3,64,32,0,69,13,1,32,1,32,0,106,33,1,32,0,65,1,107,33,0,12,0,11,11,32,1,11,16,0,32,0,35,0,106,16,0,35,1,65,1,106,36,1,11,7,0,32,0,66,3,126,11,5,0,32,0,159,11,3,0,0,11,7,0,32,0,32,1,109,11,6,0,65,1,64,0,11,7,0,32,0,45,0,0,11,11,9,1,0,65,8,11,3,104,105,33]);
var out=[];
var m=new WebAssembly.Module(B);
var inst=new WebAssembly.Instance(m,{env:{log:function(x){out.push("log "+x)},g:100}});
var e=inst.exports;
out.push(WebAssembly.Module.imports(m).map(function(i){return i.module+"."+i.name+":"+i.kind}).join(","));
out.push(WebAssembly.Module.exports(m).length);
out.push(e.ci(0,7)+" "+e.ci(1,7));
out.push(e.fib(20)+" "+e.sum(1000));
e.callLog(5);out.push(e.c.value);
out.push(String(e.big(5n))+" "+e.f(2));
try{e.trap()}catch(x){out.push(x instanceof WebAssembly.RuntimeError)}
try{e.div(1,0)}catch(x){out.push(x.constructor.name)}
out.push(String.fromCharCode.apply(null,new Uint8Array(e.mem.buffer,8,3)));
var old=e.mem.buffer;out.push(e.grow()+" "+old.byteLength+" "+e.mem.buffer.byteLength);
new Uint8Array(e.mem.buffer)[70000]=42;out.push(e.load(70000));
out.push(e.t.length+" "+(e.t.get(0)===e.t.get(0))+" "+e.t.get(1)(3));
try{new WebAssembly.Module(new Uint8Array([0,97,115,109,2,0,0,0]))}catch(x){out.push(x instanceof WebAssembly.CompileError)}
try{new WebAssembly.Instance(m,{env:{log:1,g:1}})}catch(x){out.push(x instanceof WebAssembly.LinkError)}
out.push(WebAssembly.validate(B)+" "+WebAssembly.validate(new Uint8Array([1,2])));
var g=new WebAssembly.Global({value:"i32",mutable:true},7);g.value=9;out.push(g.value);
var mem=new WebAssembly.Memory({initial:1});out.push(mem.buffer.byteLength+" "+mem.grow(2)+" "+mem.buffer.byteLength);
var BAD=[[0,97,115,109,1,0,0,0,1,5,1,96,0,1,127,3,2,1,0,10,12,1,10,0,67,0,0,128,63,65,2,106,11],[0,97,115,109,1,0,0,0,1,4,1,96,0,0,3,2,1,0,4,4,1,112,0,1,10,10,1,8,0,65,0,65,5,38,0,11],[0,97,115,109,1,0,0,0,6,6,1,112,0,65,5,11]];
out.push(BAD.map(function(a){var u=new Uint8Array(a);try{new WebAssembly.Module(u);return "ok"}catch(x){return (x instanceof WebAssembly.CompileError)+"/"+WebAssembly.validate(u)}}).join(","));
WebAssembly.instantiate(B,{env:{log:function(){},g:0}}).then(function(r){out.push("async "+r.instance.exports.fib(10));globalThis.done=out.join("|")});
