// Compare Float32 words (including the sign of zero) from Three's own loader.
// Usage: node tools/stl_reference.mjs /path/to/three.js
import { readFileSync } from 'node:fs';
import path from 'node:path';
import { pathToFileURL } from 'node:url';

const root = path.resolve( process.argv[ 2 ] );
const { STLLoader } = await import( pathToFileURL( path.join( root, 'examples/jsm/loaders/STLLoader.js' ) ) );
const loader = new STLLoader();
const cases = [];

function check( name, data, file = null ) {
	const input = file ? null : Array.from( data );
	const result = { name, file, input };
	try {
		const geometry = loader.parse( data.buffer.slice( data.byteOffset, data.byteOffset + data.byteLength ) );
		result.groups = geometry.groups.map( g => [ g.start, g.count, g.materialIndex ] );
		result.names = geometry.userData.groupNames ?? [];
		result.alpha = geometry.alpha ?? null;
		result.hasColors = !! geometry.hasColors;
		result.attributes = {};
		for ( const [ key, { array } ] of Object.entries( geometry.attributes ) ) {
			result.attributes[ key ] = Array.from( new Uint32Array( array.buffer, array.byteOffset, array.length ) );
		}
	} catch ( error ) {
		if ( ! ( error instanceof RangeError ) ) throw error;
		result.error = error.name;
	}
	cases.push( result );
}

for ( const file of [
	'ascii/pr2_head_pan.stl', 'ascii/pr2_head_tilt.stl', 'ascii/slotted_disk.stl',
	'binary/pr2_head_pan.stl', 'binary/pr2_head_tilt.stl', 'binary/colored.stl'
] ) {
	check( file, readFileSync( path.join( root, 'examples/models/stl', file ) ), file );
}

const facet = 'facet normal 0 -0 2 outer loop vertex 0 0 0 vertex -1.5 2E-3 +.4 vertex 2. 3 4 endloop endfacet';
check( 'three solids', Buffer.from( '\uFEFFsolid  Å\r\n' + facet + '\r\nendsolid Å\r\nsolid empty\nendsolid\nsolid\n' + facet + '\nendsolid' ) );

check( 'single line', Buffer.from( 'solid compact ' + facet + ' endsolid' ) );

check( 'keywords in name', Buffer.from( 'solid faceted mysolid\n' + facet + '\nendsolid faceted mysolid' ) );

// Exact length takes precedence over the ambiguous prefix. The second
// COLOR= marker wins. Face 1 uses the header, face 2 uses 5-bit RGB.
const data = Buffer.alloc( 84 + 2 * 50 );
data.write( 'solid COLOR=' );
data.write( 'COLOR=', 69 );
data.set( [ 17, 211, 72, 161 ], 75 );
data.writeUInt32LE( 2, 80 );
for ( let i = 0; i < 2; i ++ ) {
	const offset = 84 + i * 50;
	for ( let j = 0; j < 12; j ++ ) data.writeFloatLE( ( i - 0.5 ) * j, offset + j * 4 );
	data.writeUInt16LE( i ? 19 | ( 14 << 5 ) | ( 5 << 10 ) : 0x8000, offset + 48 );
}
check( 'Magics colours', data );
data.fill( 0, 0, 80 );
data.write( 'COLOR=', 70 );
check( 'marker past last tested offset', data );
check( 'trailing padding', Buffer.concat( [ data, Buffer.from( [ 1, 2 ] ) ] ) );
check( 'short header', data.subarray( 0, 83 ) );
check( 'truncated facet', data.subarray( 0, - 3 ) );
console.log( JSON.stringify( cases ) );
