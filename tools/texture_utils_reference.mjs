// Exercise all numeric texture formats and types exported by the pinned
// release, including unsupported combinations. Strings round-trip f64 and
// preserve the non-finite UV values of zero-sized surfaces.
import path from 'node:path';
import { pathToFileURL } from 'node:url';

const load = file => import( pathToFileURL( path.resolve( process.argv[ 2 ], file ) ) );
const { Texture } = await load( 'src/textures/Texture.js' );
const { TextureUtils } = await load( 'src/extras/TextureUtils.js' );
const constants = Object.entries( await load( 'src/constants.js' ) );
const ids = suffix => constants
	.filter( ( [ key, value ] ) => key.endsWith( suffix ) && typeof value === 'number' )
	.map( ( [ , value ] ) => value );
const formats = ids( 'Format' );
const types = ids( 'Type' );
const lengths = [];
for ( const [ width, height ] of [
	[ 0, 0 ], [ 1, 1 ], [ 4, 4 ], [ 5, 11 ], [ 8, 6 ], [ 17, 9 ],
	[ 24, 25 ], [ 121, 32 ], [ 0xffffffff, 0xfffffffd ]
] ) {
	for ( const format of formats ) {
		for ( const type of types ) {
			let result;
			try {
				result = String( TextureUtils.getByteLength( width, height, format, type ) );
			} catch ( error ) {
				if ( error.message.includes( 'Unknown texture type' ) ) result = 'type';
				else if ( error.message.includes( 'Unable to determine texture byte length' ) ) result = 'format';
				else throw error;
			}
			lengths.push( [ width, height, format, type, result ] );
		}
	}
}

const transforms = [];
for ( const [ width, height, aspect ] of [
	[ 640, 480, 1 ], [ 480, 640, 2 ], [ 9, 3, 3 ], [ 0, 7, 2 ], [ 0, 0, 0.5 ],
	[ 19, 0, 2 ], [ 17, 11, 0 ]
] ) {
	for ( const op of [ 'contain', 'cover', 'fill' ] ) {
		const texture = new Texture( { width, height } );
		texture.offset.set( 5, 7 );
		texture.repeat.set( 3, 2 );
		texture.center.set( 0.25, 0.875 );
		if ( TextureUtils[ op ]( texture, aspect ) !== texture ) throw new Error( op );
		texture.updateMatrix();
		const values = [ ...texture.repeat, ...texture.offset, ...texture.matrix.elements ];
		transforms.push( [ width, height, aspect, op, values.map( String ) ] );
	}
}
console.log( JSON.stringify( [ lengths, transforms ] ) );
