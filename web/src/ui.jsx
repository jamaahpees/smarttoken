import React, { useEffect, useId, useRef } from 'react'

const ICON_PATHS = {
  board: (
    <>
      <rect x="3" y="4" width="7" height="7" rx="1.5" />
      <rect x="14" y="4" width="7" height="7" rx="1.5" />
      <rect x="3" y="14" width="7" height="6" rx="1.5" />
      <rect x="14" y="14" width="7" height="6" rx="1.5" />
    </>
  ),
  routes: (
    <>
      <path d="M5 7h14M5 12h14M5 17h9" />
    </>
  ),
  recall: (
    <>
      <circle cx="11" cy="11" r="6.5" />
      <path d="M20 20l-4.2-4.2" />
    </>
  ),
  compact: (
    <>
      <path d="M4 7h16M4 12h10M4 17h7" />
      <path d="M17 14l3 3-3 3" />
    </>
  ),
  universe: (
    <>
      <circle cx="12" cy="12" r="2.2" />
      <circle cx="5" cy="6" r="1.6" />
      <circle cx="19" cy="7" r="1.6" />
      <circle cx="6" cy="18" r="1.6" />
      <circle cx="18" cy="18" r="1.6" />
      <path d="M10.4 10.6L6.3 7M13.7 10.8L17.5 8.1M10.5 13.3L7.3 16.7M13.6 13.4L16.6 16.6" />
    </>
  ),
  plus: <path d="M12 5v14M5 12h14" />,
  key: (
    <>
      <circle cx="8" cy="15" r="3.5" />
      <path d="M10.5 12.5L20 3M16.5 6.5L19 9M14 9l2 2" />
    </>
  ),
  close: <path d="M6 6l12 12M18 6L6 18" />,
  check: <path d="M5 12.5l4.5 4.5L19 7" />,
  alert: (
    <>
      <path d="M12 4l9 16H3z" />
      <path d="M12 10v4M12 17v.5" />
    </>
  ),
  refresh: (
    <>
      <path d="M20 11a8 8 0 1 0-2.3 6.3" />
      <path d="M20 4v7h-7" />
    </>
  ),
  pin: (
    <>
      <path d="M9 4h6l-1 6 3 3H7l3-3z" />
      <path d="M12 13v7" />
    </>
  ),
  copy: (
    <>
      <rect x="9" y="9" width="11" height="11" rx="2" />
      <path d="M5 15V6a2 2 0 0 1 2-2h9" />
    </>
  ),
  folder: <path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z" />,
  edit: (
    <>
      <path d="M4 20h4l10-10-4-4L4 16z" />
      <path d="M13.5 6.5l4 4" />
    </>
  ),
  archive: (
    <>
      <rect x="3" y="4" width="18" height="4" rx="1" />
      <path d="M5 8v11h14V8M10 12h4" />
    </>
  ),
  clock: (
    <>
      <circle cx="12" cy="12" r="8" />
      <path d="M12 8v4l2.5 1.5" />
    </>
  ),
  layers: (
    <>
      <path d="M12 3l9 5-9 5-9-5z" />
      <path d="M3 13l9 5 9-5" />
    </>
  ),
  chart: (
    <>
      <path d="M4 20V12M10 20V5M16 20v-8M2 20h20" />
    </>
  ),
  play: <path d="M7 4l13 8-13 8z" />,
  book: (
    <>
      <path d="M4 5a2 2 0 0 1 2-2h5v18H6a2 2 0 0 1-2-2z" />
      <path d="M13 3h5a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2h-5z" />
    </>
  ),
}

export function Icon({ name, size = 16, className = '' }) {
  return (
    <svg
      className={`icon ${className}`.trim()}
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.7"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
      focusable="false"
    >
      {ICON_PATHS[name] || null}
    </svg>
  )
}

export function Pill({ children, color }) {
  return (
    <span className="pill" style={{ '--pill-color': color }}>
      {children}
    </span>
  )
}

export function EmptyState({ image, title, children, size = 'md' }) {
  return (
    <div className={`empty-hero empty-${size}`}>
      {image && <img src={image} alt="" width="1024" height="768" loading="lazy" decoding="async" />}
      <h2>{title}</h2>
      {children}
    </div>
  )
}

function focusableIn(root) {
  if (!root) return []
  return Array.from(
    root.querySelectorAll(
      'a[href], button:not([disabled]), input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])',
    ),
  ).filter((el) => el.getClientRects().length > 0)
}

/**
 * Dialog focus management: moves focus in on mount, traps Tab, closes on Escape,
 * restores focus and body scroll on unmount.
 */
export function useDialogA11y(ref, onClose, initialFocusRef) {
  const closeRef = useRef(onClose)
  closeRef.current = onClose

  useEffect(() => {
    const previouslyFocused = document.activeElement
    const previousOverflow = document.body.style.overflow
    document.body.style.overflow = 'hidden'

    const target = initialFocusRef?.current || focusableIn(ref.current)[0]
    target?.focus?.()

    return () => {
      document.body.style.overflow = previousOverflow
      if (previouslyFocused && typeof previouslyFocused.focus === 'function') {
        previouslyFocused.focus()
      }
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [])

  const onKeyDown = (e) => {
    if (e.key === 'Escape') {
      e.stopPropagation()
      e.preventDefault()
      closeRef.current?.()
      return
    }
    if (e.key !== 'Tab') return
    const items = focusableIn(ref.current)
    if (items.length === 0) return
    const first = items[0]
    const last = items[items.length - 1]
    if (e.shiftKey && document.activeElement === first) {
      e.preventDefault()
      last.focus()
    } else if (!e.shiftKey && document.activeElement === last) {
      e.preventDefault()
      first.focus()
    }
  }

  return { onKeyDown, focusableIn: () => focusableIn(ref.current) }
}

export function Modal({ title, onClose, children, width = 560, initialFocusRef }) {
  const ref = useRef(null)
  const titleId = useId()
  const { onKeyDown } = useDialogA11y(ref, onClose, initialFocusRef)

  return (
    <div
      className="modal-bg"
      onMouseDown={(e) => {
        if (e.target === e.currentTarget) onClose()
      }}
    >
      <div
        ref={ref}
        className="modal"
        role="dialog"
        aria-modal="true"
        aria-labelledby={titleId}
        style={{ '--modal-w': `${width}px` }}
        onKeyDown={onKeyDown}
      >
        <div className="modal-head">
          <h2 id={titleId}>{title}</h2>
          <button type="button" className="icon-btn" aria-label="Close dialog" onClick={onClose}>
            <Icon name="close" />
          </button>
        </div>
        {children}
      </div>
    </div>
  )
}

export function Drawer({ label, onClose, children }) {
  const ref = useRef(null)
  const { onKeyDown } = useDialogA11y(ref, onClose)

  return (
    <>
      <div className="drawer-backdrop" onMouseDown={onClose} />
      <aside
        ref={ref}
        className="drawer"
        role="dialog"
        aria-modal="true"
        aria-label={label}
        onKeyDown={onKeyDown}
      >
        {children}
      </aside>
    </>
  )
}

export function EvidenceDialog({ mode, routeLabel, onClose, onSubmit }) {
  const [evidence, setEvidence] = React.useState('')
  const [error, setError] = React.useState('')
  const [busy, setBusy] = React.useState(false)
  const inputRef = useRef(null)
  const isVerify = mode === 'verify'

  const submit = async (e) => {
    e.preventDefault()
    if (!evidence.trim()) {
      setError('Evidence is required. Paste the command output, test result, or commit reference.')
      inputRef.current?.focus()
      return
    }
    setBusy(true)
    setError('')
    try {
      await onSubmit(evidence.trim())
      onClose()
    } catch (err) {
      setError(err.message || String(err))
      setBusy(false)
    }
  }

  return (
    <Modal
      title={isVerify ? 'Verify route with evidence' : 'Record failure with evidence'}
      onClose={onClose}
      initialFocusRef={inputRef}
      width={520}
    >
      <form onSubmit={submit} noValidate>
        {routeLabel && <p className="helper">Route: <strong>{routeLabel}</strong></p>}
        <p className="helper">
          {isVerify
            ? 'A route only becomes verified when real evidence exists: command + result, commit hash, or test output.'
            : 'Describe what failed so future recalls can learn from it.'}
        </p>
        <div className="field">
          <label htmlFor="evidence-input">
            Evidence <span className="req" aria-hidden="true">*</span>
          </label>
          <textarea
            id="evidence-input"
            ref={inputRef}
            rows={5}
            value={evidence}
            required
            aria-required="true"
            aria-invalid={error ? 'true' : undefined}
            aria-describedby={error ? 'evidence-error' : undefined}
            placeholder={isVerify ? 'cargo test --workspace → 14 passed' : 'command failed with exit code 1 because ...'}
            onChange={(e) => {
              setEvidence(e.target.value)
              if (error) setError('')
            }}
          />
          {error && (
            <div id="evidence-error" className="field-error" role="alert">
              <Icon name="alert" size={14} /> {error}
            </div>
          )}
        </div>
        <div className="modal-actions">
          <button type="button" onClick={onClose} disabled={busy}>
            Cancel
          </button>
          <button type="submit" className="primary" disabled={busy}>
            {busy ? 'Saving…' : isVerify ? 'Save verification' : 'Save failure'}
          </button>
        </div>
      </form>
    </Modal>
  )
}
