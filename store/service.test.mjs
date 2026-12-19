import test from 'node:test';
import assert from 'node:assert/strict';
import {once} from 'node:events';
import {generateKeyPairSync,verify} from 'node:crypto';
import {mkdtempSync,rmSync,writeFileSync} from 'node:fs';
import {join} from 'node:path';
import {tmpdir} from 'node:os';
import {accepts,catalog,createIssuer,serve} from './service.mjs';

const pair=generateKeyPairSync('rsa',{modulusLength:3072});
const products=catalog.map((p,i)=>({...p,id:'product'+i,
  asset:Buffer.from(JSON.stringify(Array(15).fill('#012345')))}));
const seller='store', req={sku:'pixel-forge',key:'TEST-KEY-001',device:'b'.repeat(32),challenge:'c'.repeat(32)};
function receipt(id,key) {
  return {success:true,purchase:{sale_id:'order'+id,product_id:id,license_key:key,seller_id:seller,
    refunded:false,disputed:false,chargebacked:false,currency:'usd',quantity:1,price:id==='product0'?199:99,test:false}};
}
const options={products,signingKey:pair.privateKey,seller,database:':memory:',mode:'live',verify:receipt};

test('catalog and strict one-time live receipt checks',()=>{
  assert.deepEqual(catalog.map(x=>[x.title,x.usdCents]),[['AquaDrift',199],['Pixel Forge',99]]);
  const match=(overrides,mode='live',confirmed=()=>false)=>accepts({success:true,purchase:{
    ...receipt('product1',req.key).purchase,...overrides}},req,products[1],seller,mode,confirmed);
  assert.equal(match({}),true);
  for(const field of [{product_id:'other'},{seller_id:'wrong'},{price:0},{quantity:2},{price:199},
    {license_key:'not-this-key'},{currency:'kwd'},{test:true},{test_mode:true},{refunded:true},{disputed:true},
    {chargebacked:true},{disputed:undefined},{test:undefined},{subscription_id:'abc'},{recurrence:'monthly'},
    {subscription_cancelled_at:'today'},{sale_id:''}])assert.equal(match(field),false);
  assert.equal(match({test:undefined},'live',id=>id==='orderproduct1'),true);
  assert.equal(match({test:true},'live',()=>true),false);
  assert.equal(match({test:true},'sandbox'),true);
  assert.equal(match({},'sandbox'),false);
  assert.throws(()=>createIssuer({...options,seller:''}));
});

test('signed envelope, cross-skin denial and explicit revocation',async t=>{
  let revoked=false;
  const issuer=createIssuer({...options,verify:(id,key)=>{
    const d=receipt('product1',key);d.purchase.refunded=revoked;return d;
  }});
  t.after(()=>issuer.close());
  assert.equal((await issuer.issue({...req,sku:'aquadrift'})).status,403);
  const {body}=await issuer.issue(req);
  const raw=Buffer.from(body.ticket,'base64');
  assert.equal(verify('sha256',raw,pair.publicKey,Buffer.from(body.signature,'base64')),true);
  assert.equal(raw.toString().includes(req.key),false);
  assert.equal(JSON.parse(raw).device,req.device);
  revoked=true;
  assert.equal((await issuer.issue(req)).status,403);
});

test('two seats, renewals and seven-day expiry survive a service restart',async t=>{
  const dir=mkdtempSync(join(tmpdir(),'gd-seats-'));
  t.after(()=>rmSync(dir,{recursive:true,force:true}));
  let now=2000000000;
  const open=()=>createIssuer({...options,database:join(dir,'test.sqlite'),now:()=>now});
  let issuer=open();
  try {
    for(const letter of ['a','b','a'])assert.equal((await issuer.issue({...req,device:letter.repeat(32)})).status,200);
    issuer.close();issuer=open();
    const third={...req,device:'e'.repeat(32)};
    assert.equal((await issuer.issue(third)).status,409);
    now+=604800;
    assert.equal((await issuer.issue(third)).status,200);
  } finally {issuer.close();}
});

test('loopback handler refuses origins, invalid requests, excess traffic and upstream failures',async t=>{
  const issuer=createIssuer({...options,verify:(id,key)=>{
    if(key==='TEST-DOWN')throw Error('never disclose this');
    return receipt(id,key);
  }});
  const server=serve(issuer).listen(0,'127.0.0.1');
  await once(server,'listening');
  t.after(()=>{server.close();issuer.close();});
  const url='http://127.0.0.1:'+server.address().port+'/v1/activate';
  const post=(body,headers={})=>fetch(url,{method:'POST',headers:{'Content-Type':'application/json',...headers},body:JSON.stringify(body)});
  assert.equal((await fetch(url)).status,404);
  assert.equal((await post(req,{origin:'https://example.com'})).status,415);
  assert.equal((await post({...req,sku:'../bad'})).status,400);
  assert.equal((await post({...req,device:['b'.repeat(32)]})).status,400);
  assert.equal((await post('X'.repeat(2049))).status,413);
  const outage=await post({...req,key:'TEST-DOWN'});
  assert.equal(outage.status,503);assert.deepEqual(await outage.json(),{});
  const ok=await post(req);
  assert.equal(ok.status,200);assert.equal(ok.headers.get('cache-control'),'no-store');
  assert.equal((await ok.text()).includes(req.key),false);
  for(let n=0;n<8;n++)await post({});
  assert.equal((await post(req)).status,429);
});

if(process.env.GD_FIXTURES) {
  for(const mode of ['live','sandbox']){
    const issuer=createIssuer({...options,mode,verify:(id,key)=>{
      const r=receipt(id,key);r.purchase.test=mode==='sandbox';return r;
    }});
    const {body}=await issuer.issue(req);
    const modulus=Buffer.from(pair.publicKey.export({format:'jwk'}).n,'base64url').toString('base64');
    writeFileSync(join(process.env.GD_FIXTURES,mode+'.json'),JSON.stringify(body));
    writeFileSync(join(process.env.GD_FIXTURES,'modulus.txt'),modulus);
    issuer.close();
  }
}
