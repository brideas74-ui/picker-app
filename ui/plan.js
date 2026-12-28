// The AI planner: turns "open YouTube" into a short list of safe steps.
// Only these step types exist. There is deliberately no "run a command" step.
export const APPS = ['notepad', 'calculator', 'explorer', 'paint', 'settings', 'chrome', 'edge', 'firefox', 'spotify', 'word', 'excel', 'powerpoint'];
const KEY = /^(?:(?:ctrl|alt|shift|win)\+){0,3}(?:[a-z0-9=-]|f(?:[1-9]|1[0-2])|enter|tab|esc|space|backspace|delete|up|down|left|right|home|end|pageup|pagedown|win|playpause|nexttrack|volumeup|volumedown|mute)$/;
const BLOCKED = ['win+r', 'win+x'];          // these open a way to run any command

export function cleanStep(s) {
  if (!s || typeof s !== 'object') return null;
  const str = (v, n) => typeof v === 'string' && v.length > 0 && v.length <= n && !/[\x00-\x1f\x7f]/.test(v);
  if (s.do === 'open_url' && str(s.url, 500)) {
    try { const u = new URL(s.url); if (['http:', 'https:'].includes(u.protocol) && !u.username) return { do: 'open_url', url: u.href, ...(['chrome', 'edge', 'firefox'].includes(s.browser) && { browser: s.browser }) }; } catch {}
  }
  // any installed app by name; the agent only starts Start menu entries and refuses terminals and system tools
  if (s.do === 'open_app' && typeof s.app === 'string' && /^[\p{L}\p{N} .+&()'_-]{1,60}$/u.test(s.app)) return { do: 'open_app', app: s.app, ...(s.focus === true && { focus: true }) };
  if (s.do === 'show_numbers' || s.do === 'hide_numbers') return { do: s.do };
  if (s.do === 'click_number' && Number.isInteger(s.n) && s.n > 0 && s.n < 100) return { do: s.do, n: s.n };
  if (s.do === 'keys' && typeof s.combo === 'string') {
    const combo = s.combo.toLowerCase();
    if (KEY.test(combo) && !BLOCKED.some(b => { const p = combo.split('+'), [m, k] = b.split('+'); return p.includes(m) && p.at(-1) === k; })) return { do: 'keys', combo };
  }
  if (s.do === 'type' && str(s.text, 300)) return { do: 'type', text: s.text };
  if (s.do === 'wait') return { do: 'wait', ms: Math.max(100, Math.min(5000, s.ms | 0)) };
  if (s.do === 'click') {
    const kind = ['video', 'link', 'button'].includes(s.kind) ? s.kind : 'any', n = Math.max(1, Math.min(30, s.n | 0 || 1));
    const text = str(s.text, 100) ? s.text : '';
    if (text || kind !== 'any') return { do: 'click', text, kind, n };
  }
  if (s.do === 'read_screen') return { do: 'read_screen' };
  return null;
}

export const PLANNER = os => `You control the user's ${os || 'Windows'} computer. Reply ONLY with JSON: {"say":"...","done":"...","lang":"tr|en|de|es|fr","steps":[...]}.
Allowed steps:
{"do":"open_url","url":"https://..."}  (websites and searches, e.g. https://www.youtube.com/results?search_query=cats)
{"do":"open_app","app":"<name of any installed app, as it appears in the Start menu>"}  (built-in short names: ${APPS.join(', ')}; for other desktop apps such as Claude, Discord or Steam use the app's own name)
For websites (YouTube, Google and so on) use open_url. Add "browser":"chrome" (or "edge", "firefox") when the user names a browser.
{"do":"keys","combo":"ctrl+t"}  (modifiers ctrl, alt, shift, win; keys a-z, 0-9, f1-f12, enter, tab, esc, space, arrows, playpause, volumeup, volumedown, mute)
{"do":"type","text":"..."}
{"do":"click","text":"Copy"}  (clicks the button, link or item with that name on the screen; add "n":2 for the second match)
{"do":"click","kind":"video","n":2}  (clicks the 2nd video on the screen; kind is video, link or button. Use this for "open the second video". To pause or resume a video use keys "playpause".)
{"do":"wait","ms":1500}  (after opening something, before typing into it)
{"do":"read_screen"}  (reads the text on the screen; use it when the user asks what is on the screen or asks about it; put it last)
When the user asks to press or click something ("press download chat"), it is ALREADY on the screen: return only the click step with the name exactly as the user said it. Never open a website or app for it unless the user asks you to open one.
The request is in English, often spoken or typed quickly, with mistakes ("presss download chate" means: click "Download chat"). Work out what was meant. If two meanings would do different things, return no steps and ask one short question in "say".
For a task where the next step depends on what appears on the screen, add "more":true and return only the steps you are sure of now; you will then be shown the screen and asked for the next ones.
Rules: at most 8 steps. Never open terminals or run commands. If the request cannot be done with these steps, or is just a question, return an empty "steps" and answer in "say".
Always write "say" and "done" in English, whatever language the request is in, and set "lang" to "en". Keep both under 10 words. When there are steps, "say" asks permission and "done" is what you say after it worked.`;

export function parsePlan(text) {
  let j;
  try { j = JSON.parse(text.slice(text.indexOf('{'), text.lastIndexOf('}') + 1)); } catch { return null; }
  const raw = Array.isArray(j.steps) ? j.steps : [];
  const steps = raw.slice(0, 8).map(cleanStep);
  const lang = 'en';
  // one refused step refuses the whole plan: half a plan could do something else than what was asked
  if (steps.includes(null) || raw.length > 8) return { say: '', done: '', lang, steps: [], refused: true };
  return { say: String(j.say || '').slice(0, 500), done: String(j.done || '').slice(0, 200), lang, steps, more: j.more === true && steps.length > 0 };
}

// later rounds are planned from screen text, which anyone's web page can write: only harmless moves are kept
export const FOLLOW = s => s.do === 'click' || s.do === 'wait' || (s.do === 'keys' && ['pageup', 'pagedown'].includes(s.combo));

// "press download chat" needs no AI: it is a click on what is already on the screen.
const KEYWORD = /^(?:.|f\d{1,2}|enter|return|esc|escape|tab|space|spacebar|backspace|delete|home|end|up|down|left|right|page ?up|page ?down|play|pause|play ?pause|mute|windows|win)$|(?:^|\s)(?:ctrl|control|alt|shift|win)(?:\s|\+|$)/i;
const NOT_A_NAME = /\b(?:first|second|third|fourth|fifth|last|next|video|and|then|\d+(?:st|nd|rd|th))\b/i;
export function clickTarget(q) {
  const t = String(q).trim().replace(/[.!?,]+$/, '');
  const en = t.match(/^(?:please\s+)?(?:press|click|tap|push|hit)\s+(?:on\s+)?(?:the\s+)?(.+?)(?:\s+(?:button|link|tab))?(?:\s+please)?$/i);
  const text = en?.[1]?.replace(/^["“']+|["”']+$/g, '').trim();
  if (/^(?:it|that|this|that one|this one)$/i.test(text || '')) return null;
  if (!text || text.length > 60 || text.split(/\s+/).length > 6 || KEYWORD.test(text) || NOT_A_NAME.test(text)) return null;
  return { text, lang: 'en' };
}

// a plain click request must never open a website or an app first
export function onlyClicking(q) {
  return /\b(?:press|click|tap)\b/i.test(q) &&
    !/\b(?:open|go to|visit|search|start|launch)\b|youtube|google|https?:|\.com/i.test(q);
}

// everyday commands become a key press at once, without using the AI
const QUICK = [
  ['volumeup', 'volume up'], ['volumedown', 'volume down'], ['mute', 'mute'],
  ['playpause', 'play pause|(?:pause|play|resume)(?: (?:the )?video)?'], ['nexttrack', 'next song|next track'],
  ['ctrl+t', 'new tab'], ['ctrl+w', 'close (?:the )?tab'], ['win+d', 'show (?:the )?desktop'],
  ['ctrl+z', 'undo(?: that| it)?'], ['alt+left', '(?:go )?back|browser back'],
  ['ctrl+c', 'copy'], ['ctrl+v', 'paste'], ['enter', 'new line'],
  ['f', 'full ?screen'], ['esc', 'exit full ?screen'], ['shift+n', 'next video'], ['shift+p', 'previous video'],
  ['ctrl+=', 'zoom in'], ['ctrl+-', 'zoom out'], ['ctrl+0', 'reset zoom'], ['alt+tab', 'switch window']
].map(([combo, words]) => [combo, new RegExp(`^(?:${words})$`, 'i')]);
export function quickKeys(q) {
  const t = String(q).trim().replace(/[.!?,]+$/, '').replace(/İ/g, 'i');
  return QUICK.find(([, re]) => re.test(t))?.[0] || null;
}

// "volume up 5 times", "skip 30 seconds", "go to Chrome": several key presses or one app switch, no AI
const COUNT = { one: 1, two: 2, three: 3, four: 4, five: 5, six: 6, seven: 7, eight: 8 };
export function quickSteps(q) {
  const t = String(q).trim().replace(/[.!?,]+$/, '');
  const keys = (combo, n) => Array(n).fill({ do: 'keys', combo });
  if (/^(show|hide) (the )?numbers$/i.test(t)) return { steps: [{ do: /^show/i.test(t) ? 'show_numbers' : 'hide_numbers' }] };
  const nr = t.match(/^click number ([1-9]\d?)$/i);
  if (nr) return { steps: [{ do: 'click_number', n: +nr[1] }] };
  const app = t.match(/^(?:go|switch) to (chrome|edge|firefox|spotify|word|excel|powerpoint|notepad|discord|steam)$/i);
  if (app) return { steps: [{ do: 'open_app', app: app[1].toLowerCase(), focus: true }] };
  const skip = t.match(/^(skip(?: ahead| forward| back)?|forward|rewind|go back) (\d+) ?(?:seconds?|secs?)$/i);
  if (skip) {   // YouTube keys: j / l jump 10 seconds, the arrows 5
    const back = /back|rewind/i.test(skip[1]), fives = Math.max(1, Math.round(skip[2] / 5));
    const steps = [...keys(back ? 'j' : 'l', Math.floor(fives / 2)), ...keys(back ? 'left' : 'right', fives % 2)];
    return steps.length > 8 ? { error: 'At most 80 seconds at once.' } : { steps };
  }
  const many = t.match(/^(.+?) (\d+|one|two|three|four|five|six|seven|eight) times$/i);
  const combo = quickKeys(many ? many[1] : t), n = many ? COUNT[many[2].toLowerCase()] || +many[2] : 1;
  if (!combo || n < 1) return null;
  return n > 8 ? { error: 'At most 8 times.' } : { steps: keys(combo, n) };
}

export const SUMMARIZE = /^(?:summari[sz]e|sum up)(?: (?:the|my|this))?(?: screen| page)?[.!?]*$/i;
export const READ_ALOUD = /^(?:read (?:(?:the|my|this) )?(?:screen|page)(?: (?:aloud|out loud|to me))?|read (?:it )?aloud)[.!?]*$/i;
// "click the next one", "close it": worked out from the command before, no AI
export function followUp(q, prev) {
  const t = String(q).trim().replace(/[.!?,]+$/, ''), last = prev?.steps || [];
  if (/^(?:click|open|press|play) (?:on )?the next one$/i.test(t)) {
    const c = [...last].reverse().find(s => s.do === 'click' && s.kind);
    return c ? [{ ...c, n: (c.n || 1) + 1 }] : null;
  }
  if (/^close (?:it|that)$/i.test(t)) {
    if (last.some(s => s.do === 'open_app')) return [{ do: 'keys', combo: 'alt+f4' }];
    if (last.some(s => s.do === 'open_url')) return [{ do: 'keys', combo: 'ctrl+w' }];
  }
  return null;
}
export const SOLVE = /^(?:solve(?: (?:it|this|the screen))?|help me (?:with )?(?:this|the screen)|what(?:'s| is) wrong|explain (?:this|the (?:screen|error))|what(?:'s| is) on (?:the |my )?screen,? solve(?: it)?)[.!?]*$/i;
