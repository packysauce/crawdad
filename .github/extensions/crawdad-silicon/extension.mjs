// The canvas: the crawdad figure model, drawn by someone who is not the generator.
//
// The models come from `soc figures --json`, `soc floor --json` and `soc spans <trace> --figures`. This
// serves a page that renders them — a floor as a grid, a timeline as lanes, a wave as levels —
// and it knows nothing about buses or pipelines, only the six nouns the IR has. That is the test
// of whether those nouns are a vocabulary or a transcript of one renderer.
//
// Two ways in, because a canvas should not be empty when it is opened:
//   1. open it in a crawdad checkout and it reads the repository itself;
//   2. hand it `{ figures }` from an agent, and it draws exactly what it was given.

import http from 'node:http';
import { spawn } from 'node:child_process';
import { existsSync, readFileSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

import { CanvasError, createCanvas, joinSession } from '@github/copilot-sdk/extension';

import declaration from './extension.json' with { type: 'json' };
import { page } from './page.mjs';

/** One live panel: its figures, its server, and the pages listening for changes. */
const instances = new Map();

/** Diagnostics go through the session, never stdout: stdout is the SDK's channel. */
let log = () => {};
function note(message) {
	try {
		log(message);
	} catch {
		// A logger that throws is not worth a failed canvas.
	}
}

const here = path.dirname(fileURLToPath(import.meta.url));
const ASSET_JS = readFileSync(path.join(here, 'app.js'), 'utf8');
const ASSET_CSS = readFileSync(path.join(here, 'app.css'), 'utf8');
// A vendored dependency is still a file: Cytoscape (MIT) draws the graphs and owns zoom and pan.
// Missing is not fatal — the page falls back to a list, and the charts do not need it.
let ASSET_CY = null;
try {
	ASSET_CY = readFileSync(path.join(here, 'vendor', 'cytoscape.min.js'), 'utf8');
} catch (error) {
	note(`canvas: cytoscape not vendored: ${error.message}`);
}

const MAX_FIGURES = 64;
const CARGO_TIMEOUT_MS = 30_000;
const BINARY_TIMEOUT_MS = 5_000;

function figuresFrom(input) {
	const figures = input?.figures;
	if (!Array.isArray(figures)) return [];
	return figures
		.filter(figure => figure && typeof figure === 'object' && figure.plot)
		.slice(0, MAX_FIGURES);
}

/** Send one JSON payload to every listening page. */
function broadcast(instance) {
	const message = `data: ${JSON.stringify(payload(instance))}\n\n`;
	for (const client of instance.clients) client.write(message);
}

function payload(instance) {
	return {
		figures: instance.state.figures,
		status: instance.state.status,
		error: instance.state.error,
	};
}

// --- the repository -------------------------------------------------------
//
// The extension's working directory is the workspace root. It is only trusted as a crawdad
// checkout when the generator's manifest is there; anything else stays empty rather than
// guessing at a path.

function repo() {
	const root = process.cwd();
	return existsSync(path.join(root, 'riscv', 'soc', 'Cargo.toml')) ? root : null;
}

/** The generator, preferring the binary the gate builds over a stray `cargo build` one. */
function generator(root) {
	if (process.env.CRAWDAD_SOC && existsSync(process.env.CRAWDAD_SOC)) {
		return { command: process.env.CRAWDAD_SOC, args: [], timeout: BINARY_TIMEOUT_MS };
	}
	for (const built of [
		path.join(root, 'riscv', 'build', 'soc', 'debug', 'soc'),
		path.join(root, 'riscv', 'soc', 'target', 'debug', 'soc'),
	]) {
		if (existsSync(built)) return { command: built, args: [], timeout: BINARY_TIMEOUT_MS };
	}
	return {
		command: 'cargo',
		args: ['run', '--quiet', '--manifest-path', path.join(root, 'riscv', 'soc', 'Cargo.toml'), '--'],
		timeout: CARGO_TIMEOUT_MS,
	};
}

/** Run one generator job and read the figures it printed. Resolves `[]` on any failure. */
function figuresOf(root, args) {
	const { command, args: prefix, timeout } = generator(root);
	return new Promise(resolve => {
		let done = false;
		const finish = (value, why) => {
			if (done) return;
			done = true;
			clearTimeout(timer);
			if (why) note(`canvas: soc ${args.join(' ')}: ${why}`);
			resolve(value);
		};
		const child = spawn(command, [...prefix, ...args], {
			cwd: root,
			stdio: ['ignore', 'pipe', 'pipe'],
		});
		let out = '';
		let err = '';
		child.stdout.on('data', chunk => (out += chunk));
		child.stderr.on('data', chunk => (err += chunk));
		child.on('error', error => finish([], error.message));
		child.on('close', code => {
			if (code !== 0) return finish([], (err || `exit ${code}`).trim().split('\n').slice(-2).join(' '));
			try {
				const parsed = JSON.parse(out);
				finish(Array.isArray(parsed.figures) ? parsed.figures : []);
			} catch (error) {
				finish([], `unreadable json: ${error.message}`);
			}
		});
		const timer = setTimeout(() => {
			child.kill('SIGKILL');
			finish([], `timed out after ${timeout} ms`);
		}, timeout);
	});
}

/** Every picture the repository can hand over without a build: cheap jobs, and traces on disk. */
async function gather(root) {
	const sets = [];
	const errors = [];
	const jobs = [
		['schematic', ['schematic', '--json']],
		['figures', ['figures', '--json']],
		['floor', ['floor', '--json']],
	];
	for (const [name, args] of jobs) {
		const figures = await figuresOf(root, args);
		if (figures.length) sets.push(...figures);
		else errors.push(name);
	}
	// A trace is read only when it is already there: recording one runs a whole harness, and a
	// canvas is not the place to start a build unasked. The first trace that yields pictures is
	// enough — a second one would be the same schedule under the same title.
	for (const trace of ['riscv/build/trace/cpu.json', 'riscv/build/trace/scheduler.json']) {
		if (!existsSync(path.join(root, trace))) continue;
		const figures = await figuresOf(root, ['spans', trace, '--figures']);
		if (figures.length) {
			sets.push(...figures);
			break;
		}
	}
	return { figures: sets.slice(0, MAX_FIGURES), errors };
}

/** Read the repository into the panel, then tell every page. */
async function refresh(instance) {
	if (instance.state.refreshing) return;
	const root = repo();
	if (!root) {
		instance.state.status = 'no figures: this canvas is not open in a crawdad checkout';
		instance.state.error = true;
		return;
	}
	instance.state.refreshing = true;
	instance.state.status = 'reading the repository…';
	instance.state.error = false;
	broadcast(instance);
	// A caller that hands the panel figures while the repository is being read outranks the
	// read: `load` bumps the generation, and the finished gather then stands down.
	const generation = instance.state.generation;
	try {
		const { figures, errors } = await gather(root);
		if (instance.state.generation !== generation) return;
		if (figures.length) {
			instance.state.figures = figures;
			instance.state.status = `${figures.length} figure${figures.length === 1 ? '' : 's'} from the repository`;
			instance.state.error = false;
		} else {
			instance.state.status = errors.length
				? `nothing to draw: ${errors.join(', ')} found no figures`
				: 'no figures yet';
			instance.state.error = true;
		}
	} finally {
		instance.state.refreshing = false;
		broadcast(instance);
	}
}

// --- the server -----------------------------------------------------------

function send(res, status, type, body) {
	res.writeHead(status, { 'content-type': type, 'cache-control': 'no-store' });
	res.end(body);
}

function start(instanceId, figures) {
	const clients = new Set();
	const state = {
		figures,
		status: figures.length ? `${figures.length} figures` : 'loading figures…',
		error: false,
		refreshing: false,
		// Bumped by `load`, so a repository read that started earlier cannot land on top of it.
		generation: 0,
	};
	const instance = { id: instanceId, clients, state, server: null, url: '' };

	const server = http.createServer(async (req, res) => {
		const url = req.url ?? '/';
		if (url === '/' || url === '/index.html') {
			return send(res, 200, 'text/html; charset=utf-8', page(state.figures, state.status));
		}
		if (url === '/figures') {
			return send(res, 200, 'application/json', JSON.stringify(payload(instance)));
		}
		// Assets are files, not inline script: a host that refuses inline JavaScript can still
		// fetch these, and a host that allows neither still has the static reading on the page.
		if (url === '/assets/app.js') {
			return send(res, 200, 'text/javascript; charset=utf-8', ASSET_JS);
		}
		if (url === '/assets/app.css') {
			return send(res, 200, 'text/css; charset=utf-8', ASSET_CSS);
		}
		if (url === '/assets/cytoscape.min.js') {
			if (!ASSET_CY) return send(res, 404, 'text/plain; charset=utf-8', 'not vendored');
			return send(res, 200, 'text/javascript; charset=utf-8', ASSET_CY);
		}
		if (url === '/events') {
			res.writeHead(200, {
				'content-type': 'text/event-stream',
				'cache-control': 'no-store',
				connection: 'keep-alive',
			});
			res.write(': connected\n\n');
			clients.add(res);
			req.on('close', () => clients.delete(res));
			return;
		}
		if (url === '/refresh' && req.method === 'POST') {
			await refresh(instance);
			return send(res, 200, 'application/json', JSON.stringify(payload(instance)));
		}
		send(res, 404, 'text/plain; charset=utf-8', 'not found');
	});

	instance.server = server;
	return new Promise((resolve, reject) => {
		server.once('error', reject);
		server.listen(0, '127.0.0.1', () => {
			const { port } = server.address();
			instance.url = `http://127.0.0.1:${port}/`;
			note(`canvas ${instanceId} on 127.0.0.1:${port}`);
			resolve(instance);
		});
	});
}

function stop(instance) {
	for (const client of instance.clients) client.end();
	instance.clients.clear();
	instance.server.close();
}

const actionHandlers = {
	load: async ({ instanceId, input }) => {
		const instance = instances.get(instanceId);
		if (!instance) throw new CanvasError('not_open', 'the canvas is not open');
		const figures = figuresFrom(input);
		instance.state.figures = figures;
		instance.state.generation += 1;
		instance.state.status = `${figures.length} figure${figures.length === 1 ? '' : 's'}`;
		instance.state.error = false;
		broadcast(instance);
		note(`canvas ${instanceId} loaded ${figures.length} figures`);
		// The raw result: the model this canvas is now showing, so a caller can confirm it landed.
		return { figures: figures.length };
	},
	refresh: async ({ instanceId }) => {
		const instance = instances.get(instanceId);
		if (!instance) throw new CanvasError('not_open', 'the canvas is not open');
		await refresh(instance);
		return { figures: instance.state.figures.length, status: instance.state.status };
	},
};

const session = await joinSession({
	canvases: declaration.canvases.map(canvas =>
		createCanvas({
			...canvas,
			...(canvas.actions
				? { actions: canvas.actions.map(action => ({ ...action, handler: actionHandlers[action.name] })) }
				: {}),
			open: async ({ instanceId, input }) => {
				const figures = figuresFrom(input);
				// Idempotent: reopening the same panel keeps its server and adopts the new figures.
				const existing = instances.get(instanceId);
				if (existing) {
					if (figures.length > 0) {
						existing.state.figures = figures;
						existing.state.status = `${figures.length} figures`;
						broadcast(existing);
					}
					return existing.url;
				}
				const instance = await start(instanceId, figures);
				instances.set(instanceId, instance);
				// An empty panel fills itself, without holding up the first paint.
				if (figures.length === 0) {
					refresh(instance).catch(error => note(`canvas: refresh: ${error.message}`));
				}
				return instance.url;
			},
			onClose: async ({ instanceId }) => {
				const instance = instances.get(instanceId);
				if (instance) {
					stop(instance);
					instances.delete(instanceId);
				}
			},
		}),
	),
});

// The session owns the logger; the handlers above run after it exists.
log = message => session.log(message);
