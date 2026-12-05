import {readFile,writeFile} from 'node:fs/promises';
import {createRequire} from 'node:module';
import {join} from 'node:path';
import {pathToFileURL} from 'node:url';
import {casesFor} from './routes.mjs';

const [root, temporary, port, apiPort, ...matches] = process.argv.slice(2);
const require = createRequire(pathToFileURL(join(root, 'package.json')));
const {build, preview} = await import(pathToFileURL(require.resolve('vite')).href);
const outDir = join(temporary, 'dist');
const files = new URL('.', import.meta.url);
const cases = (await casesFor(root)).filter(test => !matches.length ||
  matches.some(part => test.path.includes(part) || (test.editor && part === 'editor=' + test.editor)));
if (!cases.length) throw Error('The filter matched no routes');
await build({root, configFile:join(root, 'vite.config.ts'), logLevel:'error', build:{outDir}, plugins:[{
  name:'audit-active-queries', enforce:'pre',
  transform(source, id) {
    if (id !== join(root, 'src/app.tsx')) return;
    const marker = 'const queries = new QueryClient(';
    if (!source.includes(marker)) throw Error('Could not locate the dashboard QueryClient');
    return source.replace(marker, 'const queries = (window as any).auditClient = new QueryClient(');
  },
  transformIndexHtml() {
    return [{tag:'script', attrs:{src:'/__audit/probe.js'}, injectTo:'head-prepend'}];
  },
}]});
const proxy = {target:'http://127.0.0.1:' + apiPort, ws:true};
await preview({root, configFile:false, logLevel:'silent', build:{outDir}, preview:{
  host:'127.0.0.1', port:Number(port), strictPort:true, proxy:{'/api':proxy},
}, plugins:[{name:'local-browser-test', configurePreviewServer(server) {
  server.middlewares.use(async (req, res, next) => {
    const path = new URL(req.url, 'http://localhost').pathname;
    const journey = path.match(/^\/__audit\/preferences\/(writer|reader|friend)$/);
    if (journey && process.env.AUDIT_READER) {
      const actor = journey[1];
      if (req.method === 'GET') {
        const tokens = {writer:process.env.AUDIT_SESSION, reader:process.env.AUDIT_READER, friend:process.env.AUDIT_FRIEND};
        res.setHeader('Set-Cookie','sroster_session=' + tokens[actor] + '; Path=/; SameSite=Strict; HttpOnly');
        res.setHeader('Content-Type','text/html');
        res.end(await readFile(new URL('preferences.html', files)));
      } else if (req.method === 'POST') {
        let body = '';
        for await (const chunk of req) body += chunk;
        const result = JSON.parse(body);
        if (!Array.isArray(result.errors)) {res.writeHead(400).end(); return;}
        await writeFile(join(temporary,actor + '.json'), JSON.stringify([result]));
        res.end();
      } else res.writeHead(405).end();
    } else if (req.method === 'POST' && path === '/__audit/guest') {
      res.setHeader('Set-Cookie', 'sroster_session=; Path=/; Max-Age=0; SameSite=Strict; HttpOnly');
      res.end();
    } else if (path === '/__audit' || path === '/__audit/probe.js') {
      const isScript = path.endsWith('.js');
      res.setHeader('Content-Type', isScript ? 'text/javascript' : 'text/html');
      // Created only in isolated Chromium profiles. Standard fetch credentials and WebSocket cookies apply.
      if (!isScript) res.setHeader('Set-Cookie','sroster_session=' + process.env.AUDIT_SESSION + '; Path=/; SameSite=Strict; HttpOnly');
      res.end(await readFile(new URL(isScript ? 'probe.js' : 'index.html', files)));
    } else if (path === '/__audit/generation') {
      res.end(await readFile(join(temporary, 'fixture.generation')));
    } else if (path === '/__audit/cases') {
      res.setHeader('Content-Type','application/json');
      res.end(JSON.stringify(cases.map(test => ({
        ...test, locale:process.env.AUDIT_EDITOR_LOCALE, generations:Number(process.env.AUDIT_GENERATIONS ?? 1),
      }))));
    } else if (req.method === 'POST' && /^\/__audit\/progress\/(desktop(?:-dark)?|compact(?:-light)?|phone(?:-light)?)$/.test(path)) {
      let body = '';
      for await (const chunk of req) body += chunk;
      const {count, path:route, errors} = JSON.parse(body);
      console.log(path.split('/').pop(), count, route, errors.join(' | '));
      res.end();
    } else if (req.method === 'POST' && /^\/__audit\/results\/(desktop(?:-dark)?|compact(?:-light)?|phone(?:-light)?)$/.test(path)) {
      let body = '';
      for await (const chunk of req) body += chunk;
      const result = JSON.parse(body);
      if (!Array.isArray(result) || result.length !== cases.length) {res.writeHead(400).end(); return;}
      await writeFile(join(temporary,path.split('/').pop() + '.json'), JSON.stringify(result));
      res.end();
    } else next();
  });
}}]});
console.log('Audit ready with ' + cases.length + ' routes and tab states');
