import '@testing-library/jest-dom/vitest'
import { setLanguage } from '../../src/lib/i18n'

// jsdom の Range には, 位置を測る関数が無い (CodeMirror が, 画面を動かすときに使う)
Range.prototype.getBoundingClientRect = () => new DOMRect()
Range.prototype.getClientRects = () =>
  ({
    length: 0,
    item: () => null,
    [Symbol.iterator]: [][Symbol.iterator],
  }) as unknown as DOMRectList

// 試験の文字列は、日本語で確かめる (多言語化の試験は、tests/frontend/lib/i18n.test.ts)
setLanguage('ja')

// 新しいリリースの確認で, 本物の GitHub に問い合わせない (試験するファイルは, 偽物に差し替える)
globalThis.fetch = () => Promise.reject(new Error('no network in tests'))
