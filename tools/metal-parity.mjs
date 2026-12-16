// Compare two freshly rendered Metal frames as well as each against Three's
// reference. Keep the official e2e result, even if both renderers agree.
import { execFileSync, spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const root = fileURLToPath(new URL('../', import.meta.url));
const three = path.resolve(process.env.THREE_JS_DIR || path.join(os.homedir(), 'src/vendor/three.js'));
const env = { ...process.env, THREE_JS_DIR: three };
const defaults = ['webgpu_layers', 'webgpu_lines_fat_raycasting', 'webgpu_materials_texture_manualmipmap'];

function renderRust(name, out) {
	const testName = (name === 'webgpu_clipping' || name === 'webgpu_clipping_stencil')
		? 'clipping::' + name : name.replaceAll('-', '_');
	const file = path.join(root, 'target/e2e', name, 'actual.png');
	const previous = fs.statSync(file, { bigint: true, throwIfNoEntry: false });
	const start = BigInt(Date.now());
	const run = spawnSync('cargo', [
		'test', '--locked', '-p', 'three-rs', '--test', 'e2e', '--',
		'--exact', testName, '--include-ignored', '--test-threads=1', '--nocapture',
	], { cwd: root, env, encoding: 'utf8' });
	if (run.error) throw run.error;
	const log = path.join(out, 'rust.log');
	const output = Buffer.from(run.stdout + run.stderr);
	fs.writeFileSync(log, output);
	const fail = reason => { throw new Error(name + ' ' + reason + ' (see ' + log + ')'); };
	if (!run.stdout.includes('test ' + testName + ' ... ')) fail('the exact e2e test did not run');
	const current = fs.statSync(file, { bigint: true, throwIfNoEntry: false });
	if (!current?.isFile() || current.mtimeMs < start || current.mtimeNs === previous?.mtimeNs) {
		fail('missing or stale Rust frame, expected a fresh ' + file);
	}
	const adapter = run.stdout.match(/adapter: AdapterInfo \{ name: "(Apple [^"]+)", .*backend: Metal,/);
	if (!adapter) fail('expected Apple hardware and the Metal backend');
	const result = run.stdout.match(/compare: Comparison \{ .*num_different_pixels: (\d+), .*pass: (true|false) \}/);
	if (!result) fail('no official comparison');
	const pass = result[2] === 'true';
	const referenceMiss = run.status === 101 && run.stderr.includes('diff wrong in ');
	if (pass ? run.status !== 0 : !referenceMiss) {
		fail('unexpected cargo test result');
	}
	const png = path.join(out, 'rust.png');
	const frame = fs.readFileSync(file);
	fs.writeFileSync(png, frame);
	return { png, frame, log: output, adapter: adapter[1], pixels: Number(result[1]), pass };
}

function renderThree(name, out, html) {
	const args = ['tools/dump-webgpu.mjs', name, '--out', out];
	if (html) args.push('--html', html);
	execFileSync(process.execPath, args,
		{ cwd: root, env, stdio: 'inherit' });
	const log = fs.readFileSync(path.join(out, 'dump.json'));
	const dump = JSON.parse(log);
	const draws = cmd => {
		if (cmd?.op === 'draw') return cmd.vertexCount > 0 && cmd.instanceCount > 0;
		if (cmd?.op === 'drawIndexed') return cmd.indexCount > 0 && cmd.instanceCount > 0;
		return cmd?.op === 'drawIndirect' || cmd?.op === 'drawIndexedIndirect';
	};
	if (dump.errors.length || !dump.passes.some(p => p.kind === 'render' && p.cmds.at(-1)?.op === 'end' && p.cmds.some(draws))) {
		throw new Error(name + ' failed to render cleanly (see ' + out + '/dump.json)');
	}
	const isMetal = a => a?.vendor === 'apple' && /^metal-/.test(a.architecture) && a.isFallbackAdapter === false;
	if (!dump.adapters.length || !dump.adapters.every(isMetal)) {
		throw new Error('Expected Apple Metal hardware in Chrome, got ' + JSON.stringify(dump.adapters));
	}
	const png = path.join(out, 'actual_full.png');
	return { png, frame: fs.readFileSync(png), log, browser: dump.browser, adapter: dump.adapters[0] };
}

// The two sorting loops run on wall-clock timers even with a pinned RAF.
// Keep the normal capture and its verdict. Compare a second run with
// just the four reschedules removed, so both sides show exactly step one.
function firstSortStep(name, out) {
	const dir = path.join(out, 'first-step');
	const html = path.join(out, 'first-step.html');
	const page = fs.readFileSync(path.join(three, 'examples', name + '.html'), 'utf8');
	const timers = /setTimeout\( stepAnimation, (?:100|1000) \);/g;
	if (page.match(timers)?.length !== 4) throw new Error('Unexpected bitonic timer layout');
	fs.mkdirSync(dir);
	fs.writeFileSync(html, page.replace(timers, ''));
	const frame = renderThree(name, dir, html);
	const passes = JSON.parse(frame.log).passes;
	const dispatches = passes.flatMap(p => p.cmds).filter(c => c.op === 'dispatchWorkgroups');
	if (dispatches.length !== 7) throw new Error('Expected seven bitonic initialization and first-step dispatches');
	return frame;
}

// The page leaves a line of HTML text above two WebGPU canvases. Count
// every full-resolution RGB change in each region, before any downscaling.
// This diagnostic cannot replace the normal whole-page comparison.
function centroidRegions(browser, native) {
	const captions = { pixels: 0, anyRgbDelta: 0 };
	const panels = { pixels: 0, anyRgbDelta: 0 };
	for (let y = 0; y < browser.height; ++y) {
		const region = y < 24 ? captions : panels;
		for (let x = 0; x < browser.width; ++x) {
			const i = (y * browser.width + x) * 4;
			region.pixels++;
			for (let channel = i; channel < i + 3; ++channel) {
				if (browser.data[channel] === native.data[channel]) continue;
				region.anyRgbDelta++;
				break;
			}
		}
	}
	return { captions, panels };
}

async function measure(name, out, Image) {
	const rust = renderRust(name, out);
	const js = renderThree(name, out);
	const first = name === 'webgpu_compute_sort_bitonic' ? firstSortStep(name, out) : null;
	// Hash the exact bytes passed to the comparator. A later check can
	// detect mixed captures even when two swaps have the same pixel count.
	const sha256 = {};
	for (const [file, bytes] of [
		['rust.log', rust.log], ['rust.png', rust.frame],
		['dump.json', js.log], ['actual_full.png', js.frame],
	]) {
		sha256[file] = createHash('sha256').update(bytes).digest('hex');
	}
	if (first) {
		sha256['first-step/actual_full.png'] = createHash('sha256').update(first.frame).digest('hex');
		sha256['first-step/dump.json'] = createHash('sha256').update(first.log).digest('hex');
		sha256['first-step.html'] = createHash('sha256').update(fs.readFileSync(path.join(out, 'first-step.html'))).digest('hex');
	}
	fs.writeFileSync(path.join(out, 'evidence.json'), JSON.stringify({ name, sha256 }, null, 2) + '\n');
	const read = async (file, w, h, bytes = file) => {
		const frame = await Image.read(bytes);
		if (frame.width !== w || frame.height !== h) {
			throw new Error(file + ' expected ' + w + 'x' + h + ', got ' + frame.width + 'x' + frame.height);
		}
		return frame;
	};
	const reference = await read(path.join(three, 'examples/screenshots', name + '.jpg'), 400, 250);
	const fullNative = await read(rust.png, 800, 500, rust.frame);
	const fullBrowser = await read(js.png, 800, 500, js.frame);
	const regions = name === 'webgpu_centroid_sampling' ? centroidRegions(fullBrowser, fullNative) : undefined;
	if (regions) console.log('Centroid sampling at 800x500 (diagnostic only)', regions);
	const native = fullNative.scale(0.5);
	const browser = fullBrowser.scale(0.5);
	// Three's own Image.compare, exactly as in src/testing/compare.mjs.
	const compare = (a, b, threshold = 0.1) => a.compare(b, b.clone(), threshold);
	const passes = n => n / (reference.width * reference.height) * 100 < 0.1;
	const rustVsReference = compare(reference, native);
	if (rustVsReference !== rust.pixels || passes(rustVsReference) !== rust.pass) {
		throw new Error(name + ' Rust frame disagrees with its official test result');
	}
	const jsVsReference = compare(reference, browser);
	const rustVsJs = compare(browser, native);
	let firstStep;
	if (first) {
		const frame = (await read(first.png, 800, 500, first.frame)).scale(0.5);
		firstStep = { rustVsJs: compare(frame, native), anyRgbDelta: compare(frame, native, 0) };
		console.log('Bitonic step one (diagnostic only)', firstStep);
	}
	return {
		name, firstStep, regions, rustAdapter: rust.adapter, jsAdapter: js.adapter, browser: js.browser,
		rustVsReference, jsVsReference, rustVsJs, anyRgbDelta: compare(browser, native, 0),
		rustPass: rust.pass, jsPass: passes(jsVsReference), localPass: passes(rustVsJs),
	};
}

async function main() {
	const names = process.argv.length > 2 ? process.argv.slice(2) : defaults;
	if (!names.every(n => /^webgpu_[a-zA-Z0-9_-]+$/.test(n)) || new Set(names).size !== names.length) {
		throw new Error('usage: node tools/metal-parity.mjs [webgpu_example ...] (unique names)');
	}
	if (process.platform !== 'darwin') throw new Error('Requires an Apple Silicon Mac');
	const git = (...args) => execFileSync('git', ['-C', three, ...args], { encoding: 'utf8' }).trim();
	const revision = git('rev-parse', 'HEAD');
	if (revision !== '5f610f516730eb11e0166d9fc21dfc34538dcdeb') {
		throw new Error('Expected three.js at 5f610f5, got ' + revision);
	}
	if (git('status', '--porcelain')) {
		throw new Error('Use a clean three.js checkout at ' + three);
	}
	const { Image } = await import(pathToFileURL(path.join(three, 'test/e2e/image.js')).href);
	fs.mkdirSync(path.join(root, 'target'), { recursive: true });
	const dir = fs.mkdtempSync(path.join(root, 'target/metal-parity-'));
	console.log('three.js', revision, 'evidence', dir);
	const rows = [];
	for (const name of names) {
		const out = path.join(dir, name);
		fs.mkdirSync(out);
		rows.push(await measure(name, out, Image));
	}
	fs.writeFileSync(path.join(dir, 'report.json'), JSON.stringify({ revision, rows }, null, 2) + '\n');
	console.table(rows, ['name', 'rustVsReference', 'jsVsReference', 'rustVsJs', 'anyRgbDelta', 'rustPass', 'jsPass', 'localPass']);
	if (rows.some(row => !row.rustPass || !row.jsPass || !row.localPass)) process.exitCode = 1;
}

main().catch(error => {
	console.error(error.message);
	process.exitCode = 2;
});
