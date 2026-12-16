// Run the pinned PLYLoader directly. The Rust test compares every typed
// component, index and bounding sphere, with no generated files on disk.
import { readFileSync } from 'node:fs';
import path from 'node:path';
import { pathToFileURL } from 'node:url';

const root = path.resolve( process.argv[ 2 ] );
const { PLYLoader } = await import( pathToFileURL( path.join( root, 'examples/jsm/loaders/PLYLoader.js' ) ) );
const cases = [];
function check( name, data, file = null, mapped = false ) {
	const loader = new PLYLoader();
	if ( mapped ) {
		loader.setPropertyNameMapping( { vertical: 'y' } );
		loader.setCustomPropertyNameMapping( { labels: [ 'a', 'b' ], mixed: [ 'x', 'a' ] } );
	}
	const g = loader.parse( data.buffer.slice( data.byteOffset, data.byteOffset + data.byteLength ) );
	const attributes = {};
	for ( const [ key, { array, itemSize, normalized } ] of Object.entries( g.attributes ) ) {
		const words = array instanceof Float32Array ? new Uint32Array( array.buffer, array.byteOffset, array.length ) : array;
		attributes[ key ] = { type: array.constructor.name, itemSize, normalized, words: Array.from( words ) };
	}
	cases.push( {
		name, file, mapped, input: file ? null : Array.from( data ), attributes,
		index: g.index && Array.from( g.index.array ),
		indexType: g.index && g.index.array.constructor.name,
		sphere: [ ...g.boundingSphere.center, g.boundingSphere.radius ],
	} );
}

for ( const file of [
	'ascii/dolphins.ply', 'ascii/dolphins_colored.ply', 'binary/dolphins_le.ply',
	'binary/dolphins_be.ply', 'binary/Lucy100k.ply'
] ) {
	check( file, readFileSync( path.join( root, 'examples/models/ply', file ) ), file );
}

check( 'quads and triangles', Buffer.from( `ply
format ascii 1.0
element vertex 4
property short px
property short posy
property short z
property char nx
property char normaly
property char nz
property float32 tx
property float32 ty
property ushort diffuse_red
property ushort green
property ushort diffuse_b
element face 2
property list uint8 int16 vertex_index
end_header
0 0 0 1 -1 0 0 0 0 12345 65535
3 0 0 1 0 -1 1 0 1313 20480 200
3 3 0 1 -1 0 1 1 32768 5500 4321
0 3 0 -1 0 1 0 1 54321 12345 22222
4 0 1 2 3
3 2 1 0` ) );
check( 'custom point cloud', Buffer.from( `ply
format ascii 1.0
element vertex 2
property float x
property float vertical
property float z
property uint a
property uint b
end_header
-0 1.5 2 1000 0
-1 -1 3 4294967295 456` ), null, true );
check( 'float vertex colours', Buffer.from( `ply
format ascii 1.0
element vertex 2
property float x
property float y
property float z
property float r
property float g
property float b
end_header
0 1.5 2 .25 .5 .75
-1 3 8 1 0 .015` ) );

for ( const little of [ false, true ] ) {
	const endian = little ? 'LE' : 'BE';
	const header = Buffer.from( `ply
format binary_${ little ? 'little' : 'big' }_endian 1.0
comment µm
element sample 1
property list ushort double weights
element vertex 4
property float x
property float y
property float z
property float s
property float t
property int8 nx
property int8 ny
property int8 nz
element face 2
property uchar r
property uchar g
property uchar b
property list uchar float texcoord
property list uchar uint32 vertex_indices
end_header
`.replaceAll( '\n', '\r\n' ) );
	const body = Buffer.alloc( 512 );
	let offset = 0;
	function write( type, value ) {
		offset = body[ 'write' + type + ( type.endsWith( '8' ) ? '' : endian ) ]( value, offset );
	}
	write( 'UInt16', 2 );
	write( 'Double', 0.1 );
	write( 'Double', - 1e-10 );
	for ( let i = 0; i < 4; ++ i ) {
		for ( const v of [ i, - i, i * 0.01, 0, 0 ] ) write( 'Float', v );
		for ( const v of [ - 1, 2, i ] ) write( 'Int8', v );
	}
	for ( const corners of [ [ 0, 3, 2, 1 ], [ 2, 1, 3 ] ] ) {
		for ( const v of [ 173, 68, 244 ] ) write( 'UInt8', v );
		write( 'UInt8', 2 * corners.length );
		for ( const v of corners ) {
			write( 'Float', v / 4 );
			write( 'Float', 1 - v / 4 );
		}
		write( 'UInt8', corners.length );
		for ( const v of corners ) write( 'UInt32', v );
	}
	check( 'face attributes ' + endian, Buffer.concat( [ header, body.subarray( 0, offset ) ] ) );
}
console.log( JSON.stringify( cases ) );
