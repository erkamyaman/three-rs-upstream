// node tools/object_loader_reference.mjs [three.js checkout]
// Load the real lightmap model through the pinned ObjectLoader. Supply image
// sources in place of a browser Image element. Pixel decoding is exercised by
// the corresponding e2e test, independently of this geometry/material oracle.
import { readFileSync } from 'node:fs';
import { homedir } from 'node:os';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';

const root = process.argv[ 2 ] || process.env.THREE_JS_DIR || join( homedir(), 'src/vendor/three.js' );
const source = name => import( pathToFileURL( join( root, 'src', name + '.js' ) ) );
const { REVISION } = await source( 'constants' );
if ( REVISION !== '187dev' ) throw new Error( 'expected three.js r187dev, got ' + REVISION );
const { ObjectLoader } = await source( 'loaders/ObjectLoader' );
const { TextureSource } = await source( 'textures/TextureSource' );

const loader = new ObjectLoader();
loader.parseImages = rows => Object.fromEntries( rows.map( image => [ image.uuid, new TextureSource( { src: image.url } ) ] ) );
const path = join( root, 'examples/models/json/lightmap/lightmap.json' );
const object = loader.parse( JSON.parse( readFileSync( path, 'utf8' ) ) );
const geometry = object.geometry;
const attributes = {};
for ( const [ key, a ] of Object.entries( geometry.attributes ) ) {

	attributes[ key ] = [ a.itemSize, Array.from( new Uint32Array( a.array.buffer ) ) ];

}

const ids = new Map();
function texture( map ) {

	if ( ! ids.has( map ) ) ids.set( map, ids.size );
	return [ ids.get( map ), map.channel, map.repeat.x, map.repeat.y, map.wrapS, map.wrapT, map.anisotropy, map.flipY ];

}

const materials = object.material.map( m => [
	m.color.getHex(), m.specular.getHex(), m.emissive.getHex(), m.shininess, m.bumpScale, m.lightMapIntensity,
	texture( m.lightMap ), texture( m.bumpMap ), texture( m.specularMap )
] );
console.log( JSON.stringify( {
	matrix: object.matrix.elements,
	layers: object.layers.mask,
	attributes,
	groups: geometry.groups.map( g => [ g.start, g.count, g.materialIndex ] ),
	materials
} ) );
