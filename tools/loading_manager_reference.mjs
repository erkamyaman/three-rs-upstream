// node tools/loading_manager_reference.mjs [three.js checkout] [output]
// Exercise three.js r187dev (5f610f5) directly. Replace only fetch, so the
// cache, response decoding, URL handling and item lifecycle all run upstream.
import { writeFileSync } from 'node:fs';
import { homedir } from 'node:os';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';

const dir = process.argv[ 2 ] || process.env.THREE_JS_DIR || join( homedir(), 'src/vendor/three.js' );
const out = process.argv[ 3 ] || new URL( '../tests/fixtures/loading_manager.json', import.meta.url );
const source = name => import( pathToFileURL( join( dir, 'src', name + '.js' ) ) );
const { REVISION } = await source( 'constants' );
if ( REVISION !== '187dev' ) throw new Error( 'expected three.js r187dev, got ' + REVISION );

const { LoadingManager } = await source( 'loaders/LoadingManager' );
const { Loader } = await source( 'loaders/Loader' );
const { FileLoader } = await source( 'loaders/FileLoader' );
const { Cache } = await source( 'loaders/Cache' );

const result = {};
const base = new Loader();
const file = new FileLoader();
result.defaults = [ base.manager === file.manager, base.crossOrigin, base.withCredentials, base.path, base.resourcePath,
	base.requestHeader, Loader.DEFAULT_MATERIAL_NAME, file.responseType, file.mimeType, Cache.enabled ];

function observe( manager, events, name = url => url ) {

	manager.onStart = ( url, n, total ) => events.push( [ 'start', name( url ), n, total ] );
	manager.onProgress = ( url, n, total ) => events.push( [ 'progress', name( url ), n, total ] );
	manager.onLoad = () => events.push( [ 'load' ] );
	manager.onError = url => events.push( [ 'error', name( url ) ] );

}

const manager = new LoadingManager();
observe( manager, result.events = [] );
manager.itemStart( 'a' );
manager.itemStart( 'b' );
manager.itemError( 'b' );
manager.itemEnd( 'b' );
manager.itemEnd( 'a' );
manager.itemStart( 'c' );
manager.itemEnd( 'c' );

result.urls = [ manager.resolveURL( 'Cafe\u0301/\u1100\u1161' ) ];
manager.setURLModifier( url => url + '/e\u0301' );
result.urls.push( manager.resolveURL( 'A\u030A.png' ) );
manager.setURLModifier( undefined );
result.urls.push( manager.resolveURL( '../e\u0301' ) );

const jpg = /\.jpg$/gi;
manager.addHandler( jpg, 'jpg' ).addHandler( /\.jpg|\.png$/i, 'other' );
result.routes = [ 'a.jpg', 'a.jpg', 'b.JPG', 'x.jpeg', 'a.jpg.png' ].map( f => manager.getHandler( f ) );
manager.removeHandler( jpg );
result.routes.push( manager.getHandler( 'a.jpg' ) );

const controller = manager.abortController;
result.abort = [ manager.abortController === controller, controller.signal.aborted ];
manager.abort();
result.abort.push( controller.signal.aborted, controller === manager.abortController, manager.abortController.signal.aborted );

Cache.enabled = true;
result.cache = [ 'file:blob:https://example.org/id', 'image: \tBLO\nB:x', 'file:blob:', 'blob:local',
	'file:a/blob:x', 'file:file:blob:x', 'file:blob', 'file:data:,test', 'abc' ].map( key => {

	Cache.add( key, key );
	return [ key, Cache.get( key ) === key ];

} );

const reads = result.reads = [];
const events = result.files = [];
const files = new LoadingManager();
const prefix = 'https://unit.invalid/';
observe( files, events, url => url.slice( prefix.length ) );
const assets = new FileLoader( files );
assets.setPath( 'dir/' );
files.setURLModifier( url => prefix + url );
globalThis.ProgressEvent ??= class {};
globalThis.fetch = async request => {

	const name = decodeURIComponent( new URL( request.url ).pathname.slice( 1 ) );
	reads.push( name );
	switch ( name ) {

		case 'dir/café': return new Response( '\uFEFF{"ok":1}' );
		case 'dir/broken': return new Response( '{' );
		case 'dir/bytes': return new Response( Uint8Array.of( 239, 187, 191, 65, 255 ) );
		default: return new Response( '', { status: 404 } );

	}

};

async function load( name, type ) {

	try {

		return await assets.setResponseType( type ).loadAsync( name );

	} finally {

		// FileLoader counts itemEnd in a finally callback after load resolves.
		await new Promise( resolve => setImmediate( resolve ) );

	}

}

const data = await load( 'cafe\u0301', 'json' );
const same = await load( 'café', 'arraybuffer' );
const failures = [];
for ( const name of [ 'broken', 'broken', 'missing' ] ) {

	try { await load( name, 'json' ); } catch { failures.push( name ); }

}
Cache.enabled = false;
const text = await load( 'bytes', 'text' );
const bytes = await load( 'bytes', 'arraybuffer' );
const blob = await load( 'bytes', 'blob' );
result.decoded = [ data, data === same, failures, text, [ ...new Uint8Array( bytes ) ], [ ...new Uint8Array( await blob.arrayBuffer() ) ] ];
// Keep a single event on each line so changes in callback order are visible.
const fields = Object.entries( result ).map( ( [ key, values ] ) => {

	const body = Array.isArray( values[ 0 ] )
		? '[\n\t\t' + values.map( row => JSON.stringify( row ) ).join( ',\n\t\t' ) + '\n\t]'
		: JSON.stringify( values );
	return '\t' + JSON.stringify( key ) + ': ' + body;

} );
writeFileSync( out, '{\n' + fields.join( ',\n' ) + '\n}\n' );
