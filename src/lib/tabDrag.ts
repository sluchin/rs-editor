/**
 * x 座標にあるタブの番号を返します (どのタブにも当たらなければ, 一番近い端).
 *
 * @param x - x 座標.
 * @param rects - タブの四角 (左から順).
 * @returns タブの番号 (0 から).
 */
export function indexAt(x: number, rects: { left: number; right: number }[]): number {
  const found = rects.findIndex((rect) => x >= rect.left && x < rect.right)
  if (found >= 0) return found
  return x < rects[0].left ? 0 : rects.length - 1
}
