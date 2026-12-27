import { describe, it, expect } from 'vitest'
import { highlightFlags } from '@/lib/faces'

describe('highlightFlags', () => {
  it('\\p と \\u{...} を使う正規表現には u を付けること', () => {
    expect(highlightFlags('\\p{L}')).toBe('u')
    expect(highlightFlags('[\\u{3040}-\\u{309F}]', true)).toBe('iu')
    expect(highlightFlags('[ \\x0c]')).toBe('')
  })
})
