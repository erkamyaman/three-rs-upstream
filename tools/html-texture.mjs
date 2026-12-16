// The native HTML texture needs a layout engine for bidi text, SVG, form
// controls and CSS animation. Paint only the element. Rust renders the mesh,
// handles camera transforms and maps ray intersections to CSS coordinates.
import { readFile } from 'node:fs/promises';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';
import { createInterface } from 'node:readline';

const vendor = process.argv[2];
const examples = join(vendor, 'examples');
const pkg = name => import(pathToFileURL(join(vendor, 'node_modules', name, 'lib/puppeteer', name + '.js')));
const { default: puppeteer } = await pkg('puppeteer-core');
const executablePath = process.env.CHROME || await (await pkg('puppeteer')).default.executablePath();
const html = await readFile(join(examples, 'webgpu_materials_texture_html.html'), 'utf8');
const style = html.match(/<style>([\s\S]*?)<\/style>/)?.[1];
const content = html.match(/element\.innerHTML\s*=\s*\x60([\s\S]*?)\x60;/)?.[1];
const fruit = 'textures/758px-Canestra_di_frutta_(Caravaggio).jpg';
if (!style || !content?.includes(fruit)) throw new Error('Unexpected HTML texture template');
const src = 'data:image/jpeg;base64,' + (await readFile(join(examples, fruit))).toString('base64');
const browser = await puppeteer.launch({ executablePath, headless: true, timeout: 15000 });
try {
    const page = await browser.newPage();
    await page.setOfflineMode(true);
    await page.setViewport({ width: 900, height: 1200, deviceScaleFactor: 1 });
    // No example scripts, Three.js renderer, network or user profile.
    await page.setContent(`<!doctype html><meta charset="utf-8">
        <meta http-equiv="Content-Security-Policy" content="default-src 'none'; img-src data:; style-src 'unsafe-inline'">
        <style>body {margin:0} ${style}</style>
        <div id="draw_element">${content.replace(fruit, src)}</div>`);
    const clip = await page.evaluate(async () => {
        const panel = document.getElementById('draw_element');
        const button = panel.querySelector('button');
        button.onclick = () => { button.textContent = 'Clicked!'; };
        await panel.querySelector('img').decode();
        await document.fonts.ready;
        for (const a of document.getAnimations()) a.pause();
        return { x: 0, y: 0, width: panel.offsetWidth, height: panel.offsetHeight };
    });
    for await (const line of createInterface({ input: process.stdin })) {
        const { time, events } = JSON.parse(line);
        for (const [type, x, y] of events) {
            if (type === 'hover') await page.mouse.move(x, y);
            if (type === 'click') await page.mouse.click(x, y);
            if (type === 'text') await page.keyboard.sendCharacter(x);
            if (type === 'erase') await page.keyboard.press('Backspace');
        }
        await page.evaluate(t => {
            for (const a of document.getAnimations()) a.currentTime = t;
        }, time);
        const png = await page.screenshot({ clip, type: 'png' });
        const header = Buffer.alloc(4);
        header.writeUInt32LE(png.byteLength);
        process.stdout.write(header);
        process.stdout.write(png);
    }
} finally {
    await browser.close();
}
