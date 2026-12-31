import { describe, it, expect, vi } from 'vitest'
import { render, waitFor } from '@testing-library/react'
import LineImage from '@/components/LineImage'
import { readImage } from '@/lib/fileOps'

vi.mock('@/lib/fileOps', () => ({ readImage: vi.fn() }))

describe('LineImage', () => {
  it('reads the file once and places the image over its lines', async () => {
    vi.mocked(readImage).mockResolvedValue('data:image/png;base64,AA==')
    const first = render(<LineImage file="/tmp/a.png" index={1} rows={4} />)
    const image = await waitFor(() => {
      const found = first.container.querySelector('img')
      expect(found).not.toBeNull()
      return found as HTMLImageElement
    })
    expect(image.getAttribute('src')).toBe('data:image/png;base64,AA==')
    expect(image.style.top).toBe('-100%')
    expect(image.style.height).toBe('400%')
    // 画像の出た行に印が付く
    expect(first.container.hasAttribute('data-image')).toBe(true)
    const second = render(<LineImage file="/tmp/a.png" index={0} rows={4} />)
    expect(second.container.querySelector('img')).not.toBeNull()
    expect(readImage).toHaveBeenCalledTimes(1)
    // ファイルが変わると, 前の画像は出さずに読み直す
    vi.mocked(readImage).mockReturnValueOnce(new Promise(() => undefined))
    first.rerender(<LineImage file="/tmp/d.png" index={0} rows={4} />)
    expect(first.container.querySelector('img')).toBeNull()
    expect(first.container.hasAttribute('data-image')).toBe(false)
  })

  it('shows nothing when the file cannot be read, or after it is gone', async () => {
    vi.mocked(readImage).mockRejectedValueOnce(new Error('no'))
    const failed = render(<LineImage file="/tmp/b.png" index={0} rows={2} />)
    await waitFor(() => expect(readImage).toHaveBeenCalledWith('/tmp/b.png'))
    expect(failed.container.querySelector('img')).toBeNull()

    let answer: (url: string) => void = () => undefined
    vi.mocked(readImage).mockReturnValueOnce(new Promise((resolve) => (answer = resolve)))
    const gone = render(<LineImage file="/tmp/c.png" index={0} rows={2} />)
    gone.unmount()
    answer('data:image/png;base64,AA==')
    await Promise.resolve()
    expect(gone.container.querySelector('img')).toBeNull()
  })
})
