// run by GitHub: puts your update key and repository into the app's settings
import { readFileSync, writeFileSync } from 'node:fs';
const f = 'src-tauri/tauri.conf.json', c = JSON.parse(readFileSync(f));
if (!process.env.PUBKEY) throw new Error('Add the repository variable TAURI_PUBKEY (see README)');
c.plugins.updater = { pubkey: process.env.PUBKEY.trim(), endpoints: [`https://github.com/${process.env.REPO}/releases/latest/download/latest.json`] };
c.bundle.createUpdaterArtifacts = true;
writeFileSync(f, JSON.stringify(c, null, 2));
