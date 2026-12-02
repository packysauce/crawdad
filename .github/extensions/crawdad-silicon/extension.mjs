// The canvas: the crawdad figure model, drawn by someone who is not the generator.
//
// `soc figures --json` / `soc floor --json` / `soc spans --json` write the model. This serves a
// page that renders it: a floor as a heat grid, a timeline as lanes, a wave as levels. It knows
// nothing about buses or pipelines — only the six nouns the IR has — which is the test of whether
// those nouns are a vocabulary or a transcript of one renderer.

import http from 'node:http';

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

const MAX_FIGURES = 64;

function figuresFrom(input) {
	const figures = input?.figures;
	if (!Array.isArray(figures)) return [];
	return figures.filter(figure => figure && typeof figure === 'object' && figure.plot).slice(0, MAX_FIGURES);
}

function send(res, status, type, body) {
	res.writeHead(status, { 'content-type': type, 'cache-control': 'no-store' });
	res.end(body);
}

function start(instanceId, figures) {
	const clients = new Set();
	const state = { figures };
	const server = http.createServer((req, res) => {
		const url = req.url ?? '/';
		if (url === '/' || url === '/index.html') {
			return send(res, 200, 'text/html; charset=utf-8', page(state.figures));
		}
		if (url === '/figures') {
			return send(res, 200, 'application/json', JSON.stringify({ figures: state.figures }));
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
		send(res, 404, 'text/plain; charset=utf-8', 'not found');
	});

	return new Promise((resolve, reject) => {
		server.once('error', reject);
		server.listen(0, '127.0.0.1', () => {
			const { port } = server.address();
			note(`canvas ${instanceId} on 127.0.0.1:${port}`);
			resolve({ server, clients, state, url: `http://127.0.0.1:${port}/` });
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
		const message = `data: ${JSON.stringify({ figures })}\n\n`;
		for (const client of instance.clients) client.write(message);
		note(`canvas ${instanceId} loaded ${figures.length} figures`);
		// The raw result: the model this canvas is now showing, so a caller can confirm it landed.
		return { figures: figures.length };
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
						const message = `data: ${JSON.stringify({ figures })}\n\n`;
						for (const client of existing.clients) client.write(message);
					}
					return existing.url;
				}
				const instance = await start(instanceId, figures);
				instances.set(instanceId, instance);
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
