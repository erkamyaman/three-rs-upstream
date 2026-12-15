// Run the pinned three.js constructors. Return Float32 words so that the
// comparison catches endpoint order, negative zero and single-bit changes.
import path from 'node:path';
import { pathToFileURL } from 'node:url';

const load = file => import( pathToFileURL( path.resolve( process.argv[ 2 ], file ) ) );
const {
	BoxGeometry, BufferGeometry, EdgesGeometry, Float32BufferAttribute, Line, LineSegments, Matrix4,
	SphereGeometry, WireframeGeometry, Uint8BufferAttribute, Uint32BufferAttribute,
} = await load( 'src/Three.Core.js' );
const { BoxLineGeometry } = await load( 'examples/jsm/geometries/BoxLineGeometry.js' );
const { WireframeGeometry2 } = await load( 'examples/jsm/lines/WireframeGeometry2.js' );
const { Wireframe } = await load( 'examples/jsm/lines/webgpu/Wireframe.js' );
const { LineSegments2 } = await load( 'examples/jsm/lines/webgpu/LineSegments2.js' );

const bits = array => Array.from( new Uint32Array( array.buffer, array.byteOffset, array.length ) );
const cases = [];

function check( name, geometry, angle = 1 ) {
	const position = geometry.attributes.position;
	const edges = new EdgesGeometry( geometry, angle );
	const wire = new WireframeGeometry( geometry );
	const thin = bits( new LineSegments( wire ).computeLineDistances().geometry.attributes.lineDistance.array );
	const strip = bits( new Line( wire ).computeLineDistances().geometry.attributes.lineDistance.array );
	const wide = new WireframeGeometry2( geometry );
	wide.applyMatrix4( new Matrix4().makeTranslation( 0.75, - 0.125, 1 ) );
	const wireframe = new Wireframe( wide ).computeLineDistances();
	const distances = bits( wireframe.geometry.attributes.instanceDistanceStart.array );
	const lines = new LineSegments2( wide ).computeLineDistances();
	const lineDistances = bits( lines.geometry.attributes.instanceDistanceStart.array );
	if ( distances.length !== lineDistances.length || distances.some( ( d, i ) => d !== lineDistances[ i ] ) ) throw new Error( name );

	cases.push( {
		name, angle,
		positions: position.normalized ? null : bits( position.array ),
		normalized: position.normalized ? Array.from( position.array ) : null,
		index: geometry.index && Array.from( geometry.index.array ),
		groups: geometry.groups.map( g => [ g.start, g.count ] ),
		edges: bits( edges.attributes.position.array ),
		wire: bits( wire.attributes.position.array ),
		transformed: bits( wide.attributes.instanceStart.array ),
		distances, thin, strip,
	} );
}

function mesh( positions, indices, groups = [] ) {
	const geometry = new BufferGeometry();
	geometry.setAttribute( 'position', new Float32BufferAttribute( positions, 3 ) );
	if ( indices ) geometry.setIndex( new Uint32BufferAttribute( indices, 1 ) );
	for ( const [ start, count ] of groups ) geometry.addGroup( start, count );
	return geometry;
}

const vertices = [ 0, 0, 0, 1, 0, 0, 1, 1, 0, 0, 1, 0, 1, 1, 1 ];
const plane = [ 0, 1, 2, 0, 2, 3 ];
const crease = [ 0, 1, 2, 0, 2, 4 ];
check( 'empty', mesh( [] ) );
check( 'point and needle', mesh( vertices, [ 0, 0, 0, 0, 1, 0 ] ) );
check( 'duplicate', mesh( vertices, [ ...plane, ...plane ] ) );
check( 'same winding', mesh( vertices, [ 0, 1, 2, 0, 3, 2 ] ) );
check( 'non-manifold', mesh( vertices, [ ...crease, 0, 2, 3, 2, 0, 4 ] ) );
check( 'out-of-order groups', mesh( vertices, plane, [ [ 3, 3 ], [ 0, 6 ] ] ) );
check( 'partial group', mesh( vertices, plane, [ [ 3, 3 ] ] ) );
check( 'non-indexed group', mesh( vertices, plane, [ [ 3, 3 ] ] ).toNonIndexed() );
check( 'normalized bytes', mesh( [], crease ).setAttribute( 'position', new Uint8BufferAttribute(
	vertices.map( ( v, i ) => v * 213 + i % 4 ), 3, true ) ) );
check( 'coplanar threshold', mesh( vertices, plane ), 0 );
for ( const angle of [ 1, 89.99, 90, 90.01, 180 ] ) check( 'crease ' + angle, mesh( vertices, crease ), angle );
for ( const x of [ - 0, 0.000049, 0.000051, - 0.03125, 1e20 ] ) {
	const other = x === - 0.03125 ? - 0.0312 : 0;
	check( 'seam ' + x, mesh( [ x, 0, 0, 1, 0, 0, 0, 1, 0, 1, 0, 0, other, 0, 0, 0, - 1, 0 ] ) );
}
check( 'box', new BoxGeometry( 1, 2, 3, 2, 3, 4 ) );
check( 'sphere', new SphereGeometry( 2.2, 9, 7 ) );
check( 'sphere unindexed', new SphereGeometry( 1.3, 8, 6 ).toNonIndexed(), 42 );
const boxes = [
	[ 1, 1, 1, 1, 1, 1 ], [ 2, 4, 6, 2, 3, 4 ], [ 1.5, 2.25, 3.75, 10, 6, 12 ],
	[ 0, 2, - 3, 3, 4, 5 ], [ 2, 2, 2, 0, 0, 0 ],
].map( args => [ args, bits( new BoxLineGeometry( ...args ).attributes.position.array ) ] );
console.log( JSON.stringify( [ cases, boxes ] ) );
