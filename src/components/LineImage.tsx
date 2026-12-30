/**
 * 画面の行に重ねる画像 (`eww`). 核が空けた行の上に出します.
 */

import { type ReactElement, useEffect, useState } from 'react'
import { readImage } from '../lib/fileOps'

/** 読んだ画像 (ファイルと `data:` の URL). */
const loaded = new Map<string, string>()

/** {@link LineImage} のプロパティ. */
interface LineImageProps {
  /** 画像のファイル. */
  file: string
  /** 画像を重ねる行の中の, この行の番号 (0 から). */
  index: number
  /** 画像の行の数. */
  rows: number
}

/**
 * 画像. 高さは, 行の高さの `rows` 倍に収めます.
 *
 * @param props - プロパティ.
 * @returns 画像. 読むまでは `null`.
 */
export default function LineImage({ file, index, rows }: LineImageProps): ReactElement | null {
  // 読めたら描き直す
  const [, setRead] = useState('')
  const url = loaded.get(file)

  useEffect(() => {
    if (loaded.has(file)) return
    let stopped = false
    readImage(file)
      .then((data) => {
        loaded.set(file, data)
        if (!stopped) setRead(file)
      })
      .catch(() => undefined)
    return () => {
      stopped = true
    }
  }, [file])

  if (url === undefined) return null
  return (
    <img
      className="sv-image"
      alt=""
      src={url}
      style={{ top: `${-index * 100}%`, height: `${rows * 100}%` }}
    />
  )
}
