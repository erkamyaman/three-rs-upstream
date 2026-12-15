import { BezierInterpolant } from '../interpolants/BezierInterpolant.js';

/**
 * @param {number} t
 * @param {number} x1
 * @param {number} y1
 * @param {number} x2
 * @param {number} y2
 * @return {number}
 */
export function sampleCurve(t, x1, y1, x2, y2) {
  const curve = new BezierInterpolant([0, 1], [0, 1], 1);
  curve.outTangents = [x1, y1, 1, 1];
  curve.inTangents = [0, 0, x2, y2];
  return curve.evaluate(t)[0];
}
