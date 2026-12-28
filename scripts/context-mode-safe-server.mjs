import { spawn, execFileSync } from 'node:child_process';
import { createInterface } from 'node:readline';
import { resolve } from 'node:path';

const upstream = process.env.NEXPAD_CONTEXT_MODE_SERVER;
const git = process.env.NEXPAD_GIT_EXE || 'git';
const project = process.cwd();
const data = process.env.CONTEXT_MODE_DATA_DIR;
if (!upstream || !data) throw new Error('Set NEXPAD_CONTEXT_MODE_SERVER and CONTEXT_MODE_DATA_DIR.');
const allowed = new Set(['ctx_index', 'ctx_search', 'ctx_stats']);
const maxBytes = 2 * 1024 * 1024;
const safeEnv = {};
for (const name of ['SystemRoot','WINDIR','COMSPEC','PATH','PATHEXT','TEMP','TMP','USERPROFILE','HOME','APPDATA','LOCALAPPDATA','HOMEDRIVE','HOMEPATH','LANG','LC_ALL']) {
  if (process.env[name]) safeEnv[name] = process.env[name];
}
safeEnv.CONTEXT_MODE_DATA_DIR = data;
safeEnv.CONTEXT_MODE_REQUIRE_SECURITY = '1';
const server = spawn(process.execPath, [resolve(upstream), '--agent', 'codex'], {
  cwd: project, env: safeEnv, stdio: ['pipe', 'pipe', 'inherit'], windowsHide: true
});
const pending = new Map();
const send = (stream, msg) => stream.write(JSON.stringify(msg) + '\n');
const error = (msg, message) => {
  if (msg.id !== undefined) send(process.stdout, {jsonrpc:'2.0', id:msg.id, error:{code:-32602,message}});
};
const indexReadme = new Set(['README.md','CHANGELOG.md','AGENTS.md','TASKS.md','PROJECT_CONTEXT.md','TEAM_WORKFLOW.md','Cargo.toml','build.rs']);
function committedText(path) {
  if (typeof path !== 'string' || path.includes('\\') || path.length > 200 ||
      !/^[A-Za-z0-9_./-]+$/.test(path) || path.split('/').some(s => !s || s === '.' || s === '..' || s.startsWith('.')) ||
      /(?:password|token|secret|private|profiles?|diagnostic|credentials)/i.test(path)) throw new Error('Path must be an approved repository-relative committed text file.');
  if (!indexReadme.has(path) && !/^(?:src|docs)\/[A-Za-z0-9_./-]+\.(?:rs|md|toml|yml|yaml|txt)$/i.test(path)) throw new Error('Only committed NexPad source/documentation text is indexable.');
  // Fixed Git operations, never arbitrary shell execution or current working-tree/private reads.
  const options = {cwd:project, shell:false, windowsHide:true, maxBuffer:maxBytes, timeout:10000,
    env:{...safeEnv, GIT_OPTIONAL_LOCKS:'0', GIT_TERMINAL_PROMPT:'0'}};
  const rev = execFileSync(git, ['rev-parse','--verify','HEAD'], {...options, encoding:'utf8'}).trim();
  if (!/^[0-9a-f]{40,64}$/.test(rev)) throw new Error('Cannot resolve project commit.');
  const bytes = execFileSync(git,['cat-file','blob',rev+':'+path],options);
  const content = new TextDecoder('utf-8',{fatal:true}).decode(bytes);
  if (content.includes('\0')) throw new Error('Binary files cannot be indexed.');
  return {content, source:rev.slice(0,8)+':'+path};
}
function scopedIndex(args) {
  if (typeof args !== 'object' || args === null || Array.isArray(args) ||
      Object.keys(args).some(k => !['path','content','source'].includes(k))) throw new Error('Only path or approved raw content is allowed; URLs are disabled.');
  if (args.path !== undefined && args.content === undefined) return committedText(args.path);
  if (args.path === undefined && typeof args.content === 'string' && Buffer.byteLength(args.content) <= maxBytes &&
      (args.source === undefined || typeof args.source === 'string' && args.source.length <= 200)) return args;
  throw new Error('Specify one committed path or up to 2 MB of approved text.');
}
const fromAgent = createInterface({input:process.stdin, crlfDelay:Infinity});
fromAgent.on('line', line => {
  let msg;
  try { msg=JSON.parse(line); } catch { return; }
  if (msg.method === 'tools/call') {
    if (!allowed.has(msg.params?.name)) return error(msg, 'This tool is disabled in NexPad.');
    if (msg.params.name === 'ctx_index') {
      try { msg.params.arguments = scopedIndex(msg.params.arguments); }
      catch (e) { return error(msg, 'Index request refused: ' + e.message.split('\n')[0]); }
    }
  } else if (msg.method && !['initialize','notifications/initialized','notifications/cancelled','tools/list','ping'].includes(msg.method)) {
    return error(msg,'Method is disabled in NexPad.');
  }
  if (msg.id !== undefined && msg.method) pending.set(msg.id,msg.method);
  send(server.stdin,msg);
});
createInterface({input:server.stdout,crlfDelay:Infinity}).on('line', line => {
  let msg;
  try {msg=JSON.parse(line);} catch { return; }
  const method=pending.get(msg.id);
  if (msg.id !== undefined) pending.delete(msg.id);
  if (method==='initialize' && msg.result) msg.result.instructions='NexPad scoped Context Mode: index approved committed project text, request short searches, and inspect stats. No shell, URL, hooks, cloud, or unrestricted file reads. Verify actual code before edits.';
  if (method==='tools/list' && msg.result?.tools) {
    msg.result.tools=msg.result.tools.filter(t=>allowed.has(t.name));
    for (const t of msg.result.tools) {
      if (t.name==='ctx_index') {
        delete t.inputSchema.properties.url;
        t.description='Index one committed, repository-relative source/documentation UTF-8 file or approved raw text (2 MB max) in the local database. Use the returned source label for ctx_search. Never index private data.';
      }
      if (t.name==='ctx_search') t.description='Search the isolated local NexPad text index with focused keyword queries.';
    }
  }
  send(process.stdout,msg);
});
fromAgent.on('close',()=>server.stdin.end());
server.on('error',e=>{console.error(e.message);process.exit(1);});
server.on('exit',code=>process.exit(code??0));
