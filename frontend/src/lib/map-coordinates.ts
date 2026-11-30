export function screenToSvg(svg: SVGSVGElement) {
  const matrix = svg.getScreenCTM()?.inverse();
  if (!matrix) return null;
  return (clientX: number, clientY: number) => {
    const point = svg.createSVGPoint();
    point.x = clientX;
    point.y = clientY;
    return point.matrixTransform(matrix);
  };
}
