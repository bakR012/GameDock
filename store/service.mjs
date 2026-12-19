import { createServer } from 'node:http';
import { createHash, createPrivateKey, createPublicKey, sign } from 'node:crypto';
import { DatabaseSync } from 'node:sqlite';
import { readFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';

export const catalog = JSON.parse(readFileSync(new URL('catalog.json', import.meta.url)));
const duration = 7 * 86400;
const digest = data => createHash('sha256').update(data).digest('base64');
const flag = /^[a-f0-9]{32}$/;
export function accepts(data, request, product, seller, mode, confirmed) {
  const p = data?.purchase;
  if (data?.success !== true || !p || p.product_id !== product.id || p.seller_id !== seller ||
      p.license_key !== request.key || typeof p.sale_id !== 'string' || !p.sale_id ||
      p.refunded !== false || p.disputed !== false || p.chargebacked !== false ||
      p.subscription_id || p.recurrence || p.is_multiseat_license === true ||
      p.subscription_cancelled_at || p.subscription_failed_at || p.subscription_ended_at ||
      p.currency !== 'usd' || p.quantity !== 1) return false;
  const flags = [p.test, p.test_mode, data.test, data.test_mode].filter(x => x !== undefined);
  if (mode === 'sandbox') return flags.includes(true) && !flags.some(x => x !== true);
  // The license endpoint can omit the test flag. In that case, require the seller to
  // independently confirm a paid sale. Do not infer a live payment from a missing flag.
  return mode === 'live' && p.price === product.usdCents && !flags.some(x => x !== false) &&
    (flags.length > 0 || confirmed(p.sale_id));
}

async function lookup(id, key) {
  const response = await fetch('https://api.gumroad.com/v2/licenses/verify', {
    method: 'POST', redirect: 'error', signal: AbortSignal.timeout(6500),
    body: new URLSearchParams({ product_id: id, license_key: key, increment_uses_count: 'false' })
  });
  if (response.status === 404) return {success:false};
  if (!response.ok) throw Error('provider unavailable');
  const json = await response.json();
  if (typeof json?.success !== 'boolean') throw Error('incomplete reply');
  return json;
}

export function createIssuer({seller, products, signingKey, database, mode, verify=lookup,
                              now=()=>Math.floor(Date.now()/1000), confirmed=()=>false}) {
  if (!seller || !['live','sandbox'].includes(mode) || products.length !== 2 ||
      products[0].id === products[1].id || products.some((p,i) => !p.id || p.sku !== catalog[i].sku ||
      p.usdCents !== catalog[i].usdCents || !Buffer.isBuffer(p.asset) || p.asset.length < 1 ||
      p.asset.length > 524288) || signingKey.type !== 'private' || signingKey.asymmetricKeyType !== 'rsa' ||
      signingKey.asymmetricKeyDetails.modulusLength !== 3072 ||
      signingKey.asymmetricKeyDetails.publicExponent !== 65537n) throw Error('Incomplete issuer settings');
  const db = new DatabaseSync(database);
  db.exec('PRAGMA busy_timeout=2000; CREATE TABLE IF NOT EXISTS seats (sale TEXT, device TEXT, expires INTEGER, PRIMARY KEY (sale, device))');
  const active = db.prepare('SELECT COUNT(*) AS n FROM seats WHERE sale=? AND device<>? AND expires>?');
  const setSeat = db.prepare('INSERT OR REPLACE INTO seats VALUES(?,?,?)');
  const expire = db.prepare('DELETE FROM seats WHERE expires<=?');
  const pending = new Set();
  async function issue(req) {
    const product=products.find(p=>p.sku===req?.sku);
    if (!product || typeof req.key !== 'string' || !/^[a-z0-9_-]{8,200}$/i.test(req.key) ||
        typeof req.device !== 'string' || !flag.test(req.device) || typeof req.challenge !== 'string' ||
        !flag.test(req.challenge)) return {status:400};
    const lock = digest(req.key);
    if (pending.has(lock) || pending.size >= 12) return {status:429};
    pending.add(lock);
    try {
      const data = await verify(product.id,req.key);
      if (!accepts(data,req,product,seller,mode,confirmed)) return {status:403};
      const sale=digest(JSON.stringify([mode,seller,product.id,data.purchase.sale_id]));
      const device=digest(req.device), issued=now(), expires=issued+duration;
      db.exec('BEGIN IMMEDIATE');
      try {
        expire.run(issued);
        if (active.get(sale,device,issued).n >= 2) {
          db.exec('ROLLBACK');
          return {status:409};
        }
        setSeat.run(sale,device,expires);
        db.exec('COMMIT');
      } catch (e) { db.exec('ROLLBACK'); throw e; }
      const ticket=Buffer.from(JSON.stringify({v:1, mode, sku:product.sku, product:product.id, seller,
        device:req.device, challenge:req.challenge, issued, expires, hash:digest(product.asset)}));
      const signature=sign('sha256',ticket,signingKey);
      return {status:200,body:{ticket:ticket.toString('base64'),signature:signature.toString('base64'),
        asset:product.asset.toString('base64')}};
    } finally {pending.delete(lock);}
  }
  return {issue,close:()=>db.close()};
}

export function serve(issuer) {
  const limits = new Map();
  const server = createServer({maxHeaderSize:4096, headersTimeout:5000, requestTimeout:9000},async (req,res)=>{
    const send = (code,body={}) => {
      res.writeHead(code,{'Content-Type':'application/json','Cache-Control':'no-store',
        'X-Content-Type-Options':'nosniff','Connection':'close'});
      res.end(JSON.stringify(body));
    };
    if(req.method!=='POST' || req.url!=='/v1/activate') return send(404);
    if(req.headers.origin || req.headers['content-type']!=='application/json') return send(415);
    // Loopback only. A local HTTPS reverse proxy must overwrite X-Real-IP and rate limit at the edge.
    const client=req.headers['x-real-ip'] || req.socket.remoteAddress;
    const now=Date.now();
    for(const [key,b] of limits) if(b.until<=now) limits.delete(key);
    const block=limits.get(client) || {n:0,until:now+60000};
    if(++block.n>12 || limits.size>=4096) return send(429);
    limits.set(client,block);
    if(!(Number(req.headers['content-length'])<=2048)) return send(413);
    let data;
    try {
      let text='';
      for await(const chunk of req){ if(text.length+chunk.length>2048) return send(413); text+=chunk.toString('utf8'); }
      data=JSON.parse(text);
    } catch {return send(400);}
    try {const result=await issuer.issue(data);send(result.status,result.body);}
    catch {send(503);}
  });
  server.maxConnections=48;
  server.setTimeout(12000);
  return server;
}

if (process.argv[1] && import.meta.url===pathToFileURL(resolve(process.argv[1])).href) {
  const env=process.env, mode=env.GD_MODE;
  if(!['sandbox','live'].includes(mode)) throw Error('Set GD_MODE to sandbox or live');
  const dir=join(env.GD_PRIVATE_ROOT,mode);
  const signingKey=createPrivateKey(readFileSync(join(dir,'signing.pem')));
  const products=catalog.map((p,i)=>({...p, id:i===0?env.GD_AQUADRIFT:env.GD_FORGE,
    asset:readFileSync(join(dir, i===0?'Aquarium.png':'pixel-forge.json'))}));
  const issuer=createIssuer({seller:env.GD_SELLER, products, signingKey, mode, database:join(dir,'seats.sqlite'),
    confirmed:id=>{
      const ids=JSON.parse(readFileSync(join(dir,'confirmed-sales.json')));
      return Array.isArray(ids) && ids.includes(id);
    }});
  const jwk=createPublicKey(signingKey).export({format:'jwk'});
  console.log('Public modulus for the matching client build',Buffer.from(jwk.n,'base64url').toString('base64'));
  serve(issuer).listen(47821,'127.0.0.1');
}
