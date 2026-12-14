import { describe, it, expect } from 'vitest'
import { indexAt } from '@/lib/tabDrag'

const rects = [
  { left: 0, right: 100 },
  { left: 100, right: 200 },
]

describe('indexAt', () => {
  it('x 座標にあるタブの番号を返し、外なら近い端にすること', () => {
    expect(indexAt(50, rects)).toBe(0)
    expect(indexAt(100, rects)).toBe(1)
    expect(indexAt(-5, rects)).toBe(0)
    expect(indexAt(500, rects)).toBe(1)
  })
})
