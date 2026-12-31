import React, { useEffect, useMemo, useRef, useState } from 'react'
import { Drawer, EmptyState, EvidenceDialog, Icon, Modal, Pill } from './ui.jsx'

const IS_TAURI_SHELL =
  typeof window !== 'undefined' && Boolean(window.__TAURI_INTERNALS__ || window.__TAURI__)
const API = IS_TAURI_SHELL ? 'http://127.0.0.1:4317/api/v1' : '/api/v1'
const COLUMNS = ['draft', 'testing', 'verified', 'stale', 'archived']
const PERSONAS = ['coder', 'debugger', 'reviewer', 'planner', 'architect', 'tester', 'refactorer', 'migrator', 'ops', 'security']
const COLORS = { draft: '#94a3b8', testing: '#fbbf24', verified: '#34d399', stale: '#f87171', archived: '#64748b', path: '#a78bfa' }
const TABS = [
  { id: 'board', label: 'Board', icon: 'board' },
  { id: 'impact', label: 'Impact', icon: 'chart' },
  { id: 'routes', label: 'Routes', icon: 'routes' },
  { id: 'recall', label: 'Recall', icon: 'recall' },
  { id: 'compact', label: 'Compact', icon: 'compact' },
  { id: 'universe', label: 'Universe', icon: 'universe' },
  { id: 'guides', label: 'Guides', icon: 'book' },
]
const SAMPLE_QUERIES = ['cors preflight express', 'sqlite database is locked', 'git merge conflict lock file', 'vite env variable client']

const INT_FMT = new Intl.NumberFormat('en-US')

function fmtInt(n) {
  const v = Number.isFinite(Number(n)) ? Number(n) : 0
  return INT_FMT.format(Math.round(v))
}

function fmtMs(ms) {
  const v = Number.isFinite(ms) ? ms : 0
  if (v <= 0) return '0 ms'
  if (v < 1) return `${Math.max(1, Math.round(v * 1000))} µs`
  if (v < 100) return `${v.toFixed(1)} ms`
  if (v < 1000) return `${Math.round(v)} ms`
  return `${(v / 1000).toFixed(2)} s`
}

function fmtUptime(seconds) {
  const s = Math.max(0, Math.floor(Number(seconds) || 0))
  if (s < 60) return `${s}s`
  if (s < 3600) return `${Math.floor(s / 60)}m ${s % 60}s`
  const h = Math.floor(s / 3600)
  return `${h}h ${Math.floor((s % 3600) / 60)}m`
}

function axisNum(v) {
  if (v >= 10) return v.toFixed(0)
  if (v >= 1) return v.toFixed(1)
  return v.toFixed(2)
}

function niceCeil(v) {
  if (!(v > 0)) return 1
  const mag = 10 ** Math.floor(Math.log10(v))
  const norm = v / mag
  const step = norm <= 1 ? 1 : norm <= 2 ? 2 : norm <= 5 ? 5 : 10
  return step * mag
}

function shortQuery(text, max = 40) {
  const t = String(text || '').replace(/\s+/g, ' ').trim()
  return t.length > max ? `${t.slice(0, max - 1)}…` : t
}

function fmtClock(ts) {
  const d = new Date(ts)
  if (Number.isNaN(d.getTime())) return ts || '—'
  return d.toLocaleString(undefined, { month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit' })
}

async function api(path, opts) {
  const headers = { 'Content-Type': 'application/json' }
  const token = localStorage.getItem('smarttoken_token')
  if (token) headers.Authorization = `Bearer ${token}`
  const res = await fetch(API + path, {
    headers,
    ...opts,
  })
  const data = await res.json().catch(() => ({}))
  if (!res.ok) throw new Error(data.error || `HTTP ${res.status}`)
  return data
}

function CopyButton({ text, label = 'Copy' }) {
  const [copied, setCopied] = useState(false)
  const copy = async () => {
    try {
      await navigator.clipboard.writeText(text)
      setCopied(true)
      window.setTimeout(() => setCopied(false), 1600)
    } catch {
      /* clipboard unavailable: label stays unchanged */
    }
  }
  return (
    <button
      type="button"
      className="icon-btn"
      onClick={copy}
      aria-label={copied ? 'Copied' : label}
      title={copied ? 'Copied' : label}
    >
      <Icon name={copied ? 'check' : 'copy'} size={14} />
    </button>
  )
}

function Board({ routes, onEvent, onOpen, onNew }) {
  const [dragId, setDragId] = useState(null)
  const [overCol, setOverCol] = useState(null)
  const [pendingVerify, setPendingVerify] = useState(null)
  const [error, setError] = useState('')

  const drop = async (col) => {
    const id = dragId
    setDragId(null)
    setOverCol(null)
    if (!id) return
    const route = routes.find((x) => x.id === id)
    if (!route || route.status === col || col === 'draft') return
    if (col === 'verified') {
      setPendingVerify({ id, label: route.problem_sig })
      return
    }
    const kind = col === 'testing' ? 'testing' : col === 'stale' ? 'stale' : 'archive'
    try {
      setError('')
      await onEvent(id, kind, '')
    } catch (e) {
      setError(e.message)
    }
  }

  if (routes.length === 0) {
    return (
      <EmptyState image="/brand/empty-board.png" title="No routes yet">
        <p className="muted">
          Create your first route, or seed examples with <code>smarttoken init</code>. Every route stays a draft until a real
          verification event marks it trusted.
        </p>
        <div className="empty-actions">
          <button type="button" className="primary" onClick={onNew}>
            <Icon name="plus" size={15} /> Create first route
          </button>
        </div>
      </EmptyState>
    )
  }

  return (
    <>
      {error && (
        <div className="alert error" role="alert">
          <Icon name="alert" size={15} /> {error}
        </div>
      )}
      <div className="board" role="region" aria-label="Route status board">
        {COLUMNS.map((col) => {
          const items = routes.filter((r) => r.status === col)
          return (
            <section
              key={col}
              className={`column${overCol === col ? ' is-over' : ''}`}
              aria-label={`${col} routes`}
              onDragOver={(e) => {
                e.preventDefault()
                if (overCol !== col) setOverCol(col)
              }}
              onDragLeave={(e) => {
                if (!e.currentTarget.contains(e.relatedTarget)) {
                  setOverCol((c) => (c === col ? null : c))
                }
              }}
              onDrop={(e) => {
                e.preventDefault()
                drop(col)
              }}
            >
              <header className="column-head">
                <span className="dot" style={{ background: COLORS[col] }} aria-hidden="true" />
                <span className="column-title">{col}</span>
                <span className="count">{items.length}</span>
              </header>
              <div className="column-body">
                {items.map((r) => (
                  <button
                    type="button"
                    key={r.id}
                    className={`card${dragId === r.id ? ' is-dragging' : ''}`}
                    draggable
                    onDragStart={(e) => {
                      setDragId(r.id)
                      e.dataTransfer.effectAllowed = 'move'
                      e.dataTransfer.setData('text/plain', r.id)
                    }}
                    onDragEnd={() => {
                      setDragId(null)
                      setOverCol(null)
                    }}
                    onClick={() => onOpen(r.id)}
                  >
                    <span className="card-title">
                      {r.pinned && (
                        <>
                          <Icon name="pin" size={12} />
                          <span className="sr-only">Pinned: </span>
                        </>
                      )}
                      {r.problem_sig}
                    </span>
                    <span className="card-meta">
                      <Pill color={COLORS[col]}>{r.task_type}</Pill>
                      {r.stack.slice(0, 3).map((s) => (
                        <span key={s} className="tag">{s}</span>
                      ))}
                    </span>
                  </button>
                ))}
                {items.length === 0 && <div className="column-empty">Drop route here</div>}
              </div>
            </section>
          )
        })}
      </div>
      {pendingVerify && (
        <EvidenceDialog
          mode="verify"
          routeLabel={pendingVerify.label}
          onClose={() => setPendingVerify(null)}
          onSubmit={(evidence) => onEvent(pendingVerify.id, 'verify', evidence)}
        />
      )}
    </>
  )
}

function RouteDrawer({ id, onClose, onEvent, onSaved }) {
  const [data, setData] = useState(null)
  const [err, setErr] = useState('')
  const [loading, setLoading] = useState(true)
  const [editing, setEditing] = useState(false)
  const [form, setForm] = useState(null)
  const [evidenceMode, setEvidenceMode] = useState(null)
  const [busy, setBusy] = useState('')
  const [saving, setSaving] = useState(false)

  const load = async () => {
    try {
      const d = await api(`/routes/${id}`)
      setData(d)
      setForm({
        problem_sig: d.route.problem_sig,
        task_type: d.route.task_type,
        stack: d.route.stack.join(', '),
        persona: d.route.persona.join(', '),
        verify_cmd: d.route.verify_cmd,
        body: d.route.body,
        pinned: d.route.pinned,
      })
      setErr('')
    } catch (e) {
      setErr(e.message)
    } finally {
      setLoading(false)
    }
  }

  useEffect(() => {
    setLoading(true)
    setData(null)
    setEditing(false)
    load()
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [id])

  const quickEvent = async (kind) => {
    setBusy(kind)
    try {
      setErr('')
      await onEvent(id, kind, '')
      await load()
      onSaved()
    } catch (e) {
      setErr(e.message)
    } finally {
      setBusy('')
    }
  }

  const submitEvidence = async (evidence) => {
    await onEvent(id, evidenceMode, evidence)
    await load()
    onSaved()
  }

  const save = async () => {
    if (!form.problem_sig.trim()) {
      setErr('Problem signature is required.')
      return
    }
    setSaving(true)
    try {
      setErr('')
      await api(`/routes/${id}`, {
        method: 'PUT',
        body: JSON.stringify({
          problem_sig: form.problem_sig,
          task_type: form.task_type,
          stack: form.stack.split(',').map((s) => s.trim()).filter(Boolean),
          persona: form.persona.split(',').map((s) => s.trim()).filter(Boolean),
          verify_cmd: form.verify_cmd,
          body: form.body,
          pinned: form.pinned,
        }),
      })
      setEditing(false)
      await load()
      onSaved()
    } catch (e) {
      setErr(e.message)
    } finally {
      setSaving(false)
    }
  }

  const r = data?.route
  return (
    <>
      <Drawer label="Route details" onClose={onClose}>
        <div className="drawer-head">
          <div className="drawer-heading">
            <span className="eyebrow">Route</span>
            <strong className="mono">{id}</strong>
          </div>
          <button type="button" className="icon-btn" aria-label="Close route details" onClick={onClose}>
            <Icon name="close" />
          </button>
        </div>
        <div className="drawer-body">
          {err && (
            <div className="alert error" role="alert">
              <Icon name="alert" size={15} /> {err}
            </div>
          )}
          {loading && !data && !err && (
            <div className="loading-state" role="status">
              <span className="spinner" aria-hidden="true" /> Loading route…
            </div>
          )}
          {data && r && (
            <>
              <div className="row">
                <Pill color={COLORS[r.status]}>{r.status}</Pill>
                <Pill color="#38bdf8">{r.scope}</Pill>
                {r.pinned && <Pill color="#fbbf24">pinned</Pill>}
                <span className="muted" title="Decayed confidence from verify/fail evidence">
                  confidence {Number(r.confidence ?? 0.5).toFixed(2)}
                </span>
                <span className="muted">ok {data.outcomes.ok} · fail {data.outcomes.fail}</span>
              </div>
              {!editing ? (
                <>
                  <h2>{r.problem_sig}</h2>
                  <div className="meta-grid">
                    <div className="meta-cell"><span className="meta-label">task type</span><span>{r.task_type}</span></div>
                    <div className="meta-cell"><span className="meta-label">stack</span><span>{r.stack.join(', ') || '—'}</span></div>
                    <div className="meta-cell"><span className="meta-label">persona</span><span>{r.persona.join(', ') || '—'}</span></div>
                    <div className="meta-cell"><span className="meta-label">tool version</span><span>{r.tool_version || '—'}</span></div>
                  </div>

                  <div className="block-head">
                    <span className="label">Verify command</span>
                    {r.verify_cmd && <CopyButton text={r.verify_cmd} label="Copy verify command" />}
                  </div>
                  <pre className="code">{r.verify_cmd || '—'}</pre>

                  <span className="label">Body</span>
                  <pre className="body">{r.body || '—'}</pre>

                  <div className="actions" role="group" aria-label="Route actions">
                    <button type="button" className="primary" onClick={() => setEvidenceMode('verify')}>
                      <Icon name="check" size={15} /> Verify + evidence
                    </button>
                    <button type="button" className="danger-ghost" onClick={() => setEvidenceMode('fail')}>Fail</button>
                    <button type="button" onClick={() => quickEvent('testing')} disabled={!!busy}>
                      {busy === 'testing' ? 'Saving…' : 'Mark testing'}
                    </button>
                    <button type="button" onClick={() => quickEvent('stale')} disabled={!!busy}>
                      {busy === 'stale' ? 'Saving…' : 'Mark stale'}
                    </button>
                    <button type="button" onClick={() => quickEvent('archive')} disabled={!!busy}>
                      <Icon name="archive" size={14} /> {busy === 'archive' ? 'Archiving…' : 'Archive'}
                    </button>
                    <button type="button" onClick={() => quickEvent('pin')} disabled={!!busy} aria-pressed={r.pinned}>
                      <Icon name="pin" size={14} /> {r.pinned ? 'Unpin' : 'Pin'}
                    </button>
                    <button type="button" onClick={() => setEditing(true)}>
                      <Icon name="edit" size={14} /> Edit
                    </button>
                  </div>
                </>
              ) : (
                <form
                  onSubmit={(e) => {
                    e.preventDefault()
                    save()
                  }}
                >
                  <h2>Edit route</h2>
                  <div className="field">
                    <label htmlFor="edit-problem">Problem signature <span className="req" aria-hidden="true">*</span></label>
                    <input
                      id="edit-problem"
                      value={form.problem_sig}
                      required
                      onChange={(e) => setForm({ ...form, problem_sig: e.target.value })}
                    />
                  </div>
                  <div className="form-grid">
                    <div className="field">
                      <label htmlFor="edit-task">Task type</label>
                      <input id="edit-task" value={form.task_type} onChange={(e) => setForm({ ...form, task_type: e.target.value })} />
                    </div>
                    <div className="field">
                      <label htmlFor="edit-stack">Stack <span className="muted">(comma separated)</span></label>
                      <input id="edit-stack" value={form.stack} onChange={(e) => setForm({ ...form, stack: e.target.value })} />
                    </div>
                    <div className="field">
                      <label htmlFor="edit-persona">Persona <span className="muted">(comma separated)</span></label>
                      <input id="edit-persona" value={form.persona} onChange={(e) => setForm({ ...form, persona: e.target.value })} />
                    </div>
                    <div className="field">
                      <label htmlFor="edit-verify">Verify command</label>
                      <input id="edit-verify" value={form.verify_cmd} onChange={(e) => setForm({ ...form, verify_cmd: e.target.value })} />
                    </div>
                  </div>
                  <div className="field">
                    <label htmlFor="edit-body">Body</label>
                    <textarea id="edit-body" rows={14} value={form.body} onChange={(e) => setForm({ ...form, body: e.target.value })} />
                  </div>
                  <div className="actions">
                    <button type="submit" className="primary" disabled={saving}>
                      {saving ? 'Saving…' : 'Save changes'}
                    </button>
                    <button type="button" onClick={() => setEditing(false)} disabled={saving}>Cancel</button>
                  </div>
                </form>
              )}

              <div className="section-title">
                <Icon name="clock" size={14} /> History <span className="count">{data.events.length}</span>
              </div>
              <div className="events">
                {data.events.map((ev) => (
                  <div key={ev.id} className="event">
                    <div className="event-head">
                      <Pill color={ev.kind === 'verify' ? '#34d399' : ev.kind === 'fail' ? '#f87171' : '#94a3b8'}>{ev.kind}</Pill>
                      <span className="muted mono">{ev.created_at}</span>
                    </div>
                    {ev.evidence && <pre className="event-evidence">{ev.evidence}</pre>}
                  </div>
                ))}
                {data.events.length === 0 && <span className="muted">No events yet. Verification evidence will appear here.</span>}
              </div>
            </>
          )}
        </div>
      </Drawer>
      {evidenceMode && (
        <EvidenceDialog
          mode={evidenceMode}
          routeLabel={r?.problem_sig}
          onClose={() => setEvidenceMode(null)}
          onSubmit={submitEvidence}
        />
      )}
    </>
  )
}

function NewRoute({ onClose, onCreated }) {
  const [f, setF] = useState({ problem_sig: '', task_type: 'bugfix', stack: '', persona: 'coder', verify_cmd: '', body: '' })
  const [err, setErr] = useState('')
  const [busy, setBusy] = useState(false)
  const sigRef = useRef(null)

  const submit = async (e) => {
    e.preventDefault()
    if (!f.problem_sig.trim()) {
      setErr('Problem signature is required.')
      sigRef.current?.focus()
      return
    }
    setBusy(true)
    try {
      setErr('')
      await api('/routes', {
        method: 'POST',
        body: JSON.stringify({
          ...f,
          stack: f.stack.split(',').map((s) => s.trim()).filter(Boolean),
          persona: f.persona.split(',').map((s) => s.trim()).filter(Boolean),
        }),
      })
      onCreated()
      onClose()
    } catch (e2) {
      setErr(e2.message)
      setBusy(false)
    }
  }

  return (
    <Modal title="New route" onClose={onClose} width={640} initialFocusRef={sigRef}>
      <form onSubmit={submit} noValidate>
        <p className="helper">New routes start as drafts. Add evidence later to verify them.</p>
        {err && (
          <div className="alert error" role="alert">
            <Icon name="alert" size={15} /> {err}
          </div>
        )}
        <div className="field">
          <label htmlFor="new-problem">Problem signature <span className="req" aria-hidden="true">*</span></label>
          <input
            id="new-problem"
            ref={sigRef}
            value={f.problem_sig}
            required
            aria-required="true"
            placeholder="Short, searchable symptom or task"
            onChange={(e) => setF({ ...f, problem_sig: e.target.value })}
          />
        </div>
        <div className="form-grid">
          <div className="field">
            <label htmlFor="new-task">Task type</label>
            <input id="new-task" value={f.task_type} onChange={(e) => setF({ ...f, task_type: e.target.value })} />
          </div>
          <div className="field">
            <label htmlFor="new-stack">Stack <span className="muted">(comma separated)</span></label>
            <input id="new-stack" value={f.stack} onChange={(e) => setF({ ...f, stack: e.target.value })} placeholder="rust, sqlite" />
          </div>
          <div className="field">
            <label htmlFor="new-persona">Persona <span className="muted">(comma separated)</span></label>
            <input id="new-persona" value={f.persona} onChange={(e) => setF({ ...f, persona: e.target.value })} />
          </div>
          <div className="field">
            <label htmlFor="new-verify">Verify command</label>
            <input id="new-verify" value={f.verify_cmd} onChange={(e) => setF({ ...f, verify_cmd: e.target.value })} placeholder="cargo test -p ..." />
          </div>
        </div>
        <div className="field">
          <label htmlFor="new-body">Body</label>
          <textarea
            id="new-body"
            rows={9}
            value={f.body}
            onChange={(e) => setF({ ...f, body: e.target.value })}
            placeholder={'## Gejala\n## Langkah\n## Verifikasi\n## Jebakan\n## Bukti'}
          />
        </div>
        <div className="modal-actions">
          <button type="button" onClick={onClose} disabled={busy}>Cancel</button>
          <button type="submit" className="primary" disabled={busy}>
            {busy ? 'Creating…' : 'Create draft'}
          </button>
        </div>
      </form>
    </Modal>
  )
}

function RoutesPanel({ routes, onOpen, onNew }) {
  const [q, setQ] = useState('')
  const needle = q.trim().toLowerCase()
  const filtered = routes.filter((r) => {
    if (!needle) return true
    return (
      r.problem_sig.toLowerCase().includes(needle) ||
      r.stack.join(' ').toLowerCase().includes(needle) ||
      r.task_type.toLowerCase().includes(needle) ||
      r.persona.join(' ').toLowerCase().includes(needle)
    )
  })

  if (routes.length === 0) {
    return (
      <EmptyState image="/brand/empty-board.png" title="Your route library is empty">
        <p className="muted">
          Routes capture verified problem → fix knowledge. Create one manually or run <code>smarttoken init</code> to seed examples.
        </p>
        <div className="empty-actions">
          <button type="button" className="primary" onClick={onNew}>
            <Icon name="plus" size={15} /> Create route
          </button>
        </div>
      </EmptyState>
    )
  }

  return (
    <div className="panel">
      <div className="toolbar">
        <div className="field field-grow">
          <label htmlFor="routes-filter">Search routes</label>
          <input
            id="routes-filter"
            type="search"
            value={q}
            placeholder="Filter by symptom, stack, task type, persona…"
            onChange={(e) => setQ(e.target.value)}
          />
        </div>
        <div className="toolbar-meta">
          <span className="muted" role="status" aria-live="polite">
            {filtered.length} of {routes.length} routes
          </span>
          {q && (
            <button type="button" onClick={() => setQ('')}>Clear</button>
          )}
        </div>
      </div>

      {filtered.length === 0 ? (
        <div className="empty-state-inline">
          <Icon name="recall" size={22} />
          <p>No routes match “{q}”.</p>
          <button type="button" onClick={() => setQ('')}>Clear filter</button>
        </div>
      ) : (
        <div className="list">
          {filtered.map((r) => (
            <button type="button" key={r.id} className="hit" onClick={() => onOpen(r.id)}>
              <span className="hit-head">
                <strong>
                  {r.pinned && (
                    <>
                      <Icon name="pin" size={12} />
                      <span className="sr-only">Pinned: </span>
                    </>
                  )}
                  {r.problem_sig}
                </strong>
                <Pill color={COLORS[r.status]}>{r.status}</Pill>
              </span>
              <span className="card-meta">
                <span className="tag">{r.task_type}</span>
                {r.stack.map((s) => <span key={s} className="tag">{s}</span>)}
                {r.persona.map((p) => <span key={p} className="tag match">{p}</span>)}
              </span>
            </button>
          ))}
        </div>
      )}
    </div>
  )
}

function RecallPanel({ onOpen }) {
  const [q, setQ] = useState('')
  const [persona, setPersona] = useState('')
  const [budget, setBudget] = useState(16000)
  const [res, setRes] = useState(null)
  const [err, setErr] = useState('')
  const [loading, setLoading] = useState(false)
  const inputRef = useRef(null)

  const recall = async (query) => {
    const text = (query ?? q).trim()
    if (!text) {
      setErr('Enter a task or symptom to recall.')
      inputRef.current?.focus()
      return
    }
    setErr('')
    setLoading(true)
    try {
      const d = await api('/recall', {
        method: 'POST',
        body: JSON.stringify({ query: text, persona: persona || null, budget_tokens: Number(budget) }),
      })
      setRes(d)
    } catch (e) {
      setErr(e.message)
    } finally {
      setLoading(false)
    }
  }

  const sample = (text) => {
    setQ(text)
    recall(text)
  }

  return (
    <div className="panel">
      <form
        className="toolbar"
        onSubmit={(e) => {
          e.preventDefault()
          recall()
        }}
      >
        <div className="field field-grow">
          <label htmlFor="recall-query">Task or symptom</label>
          <input
            id="recall-query"
            ref={inputRef}
            value={q}
            placeholder="Describe the task or symptom…"
            onChange={(e) => setQ(e.target.value)}
          />
        </div>
        <div className="field">
          <label htmlFor="recall-persona">Persona</label>
          <select id="recall-persona" value={persona} onChange={(e) => setPersona(e.target.value)}>
            <option value="">All personas</option>
            {PERSONAS.map((p) => <option key={p}>{p}</option>)}
          </select>
        </div>
        <div className="field field-budget">
          <label htmlFor="recall-budget">Token budget</label>
          <input
            id="recall-budget"
            type="number"
            min="100"
            step="100"
            value={budget}
            onChange={(e) => setBudget(e.target.value)}
          />
        </div>
        <button type="submit" className="primary toolbar-submit" disabled={loading}>
          {loading ? <span className="spinner" aria-hidden="true" /> : <Icon name="recall" size={15} />}
          {loading ? 'Recalling…' : 'Recall'}
        </button>
      </form>

      {err && (
        <div className="alert error" role="alert">
          <Icon name="alert" size={15} /> {err}
        </div>
      )}

      {!res && !loading && (
        <EmptyState image="/brand/empty-recall.png" title="Recall what actually worked" size="sm">
          <p className="muted">
            Describe a task or symptom. SmartToken ranks routes by lexical and embedding similarity, weighted by real outcomes,
            and packs the result inside your token budget.
          </p>
          <div className="sample-row" aria-label="Example queries">
            {SAMPLE_QUERIES.map((s) => (
              <button type="button" key={s} className="chip-btn" onClick={() => sample(s)}>{s}</button>
            ))}
          </div>
        </EmptyState>
      )}

      {res && (
        <section aria-label="Recall results">
          <div className="meter">
            <div className="meter-head">
              <span>
                Tokens used <strong>{res.tokens_used}</strong> / budget {res.budget_tokens}
              </span>
              <span className="muted">{res.hits.length} hits</span>
            </div>
            <div
              className="meter-bar"
              role="progressbar"
              aria-label="Token budget used"
              aria-valuemin={0}
              aria-valuemax={res.budget_tokens}
              aria-valuenow={Math.min(res.tokens_used, res.budget_tokens)}
            >
              <div style={{ width: `${Math.min(100, (res.tokens_used / Math.max(1, res.budget_tokens)) * 100)}%` }} />
            </div>
          </div>
          <div className="list" style={{ marginTop: 12 }}>
            {res.hits.map((h) => (
              <button type="button" key={h.route.id} className="hit" onClick={() => onOpen(h.route.id)}>
                <span className="hit-head">
                  <strong>{h.route.problem_sig}</strong>
                  <span className="score">{h.score.toFixed(3)}</span>
                </span>
                <span className="card-meta">
                  <Pill color={COLORS[h.route.status]}>{h.route.status}</Pill>
                  <span className="tag">sim {h.similarity.toFixed(2)}</span>
                  <span className="tag">success {h.success_rate.toFixed(2)}</span>
                  <span className="tag">{h.tokens} tok</span>
                  {h.matched.slice(0, 5).map((m) => <span key={m} className="tag match">{m}</span>)}
                </span>
              </button>
            ))}
          </div>
          {res.hits.length === 0 && (
            <div className="empty-state-inline">
              <Icon name="recall" size={22} />
              <p>No routes matched that query. Try broader wording or a different persona.</p>
            </div>
          )}
        </section>
      )}
    </div>
  )
}

function CompactPanel({ onDone, onOpen }) {
  const [est, setEst] = useState(null)
  const [applied, setApplied] = useState(null)
  const [err, setErr] = useState('')
  const [loading, setLoading] = useState(true)
  const [busy, setBusy] = useState(false)

  const estimate = async () => {
    setLoading(true)
    setErr('')
    try {
      setEst(await api('/compact/estimate'))
    } catch (e) {
      setErr(e.message)
    } finally {
      setLoading(false)
    }
  }

  const apply = async () => {
    if (!window.confirm('Apply deterministic compaction? Archived routes are kept and reversible.')) return
    setBusy(true)
    try {
      setErr('')
      const result = await api('/compact/apply', { method: 'POST' })
      setApplied(result)
      setEst(await api('/compact/estimate'))
      onDone()
    } catch (e) {
      setErr(e.message)
    } finally {
      setBusy(false)
    }
  }

  useEffect(() => {
    estimate()
  }, [])

  const canApply = est && (est.clusters.length > 0 || est.stale_ids.length > 0) && !busy
  const empty = est && est.clusters.length === 0 && est.stale_ids.length === 0

  return (
    <div className="panel">
      <div className="toolbar">
        <div className="field-grow toolbar-text">
          <strong>Deterministic compaction</strong>
          <span className="muted">Merges duplicate verified routes into knowledge paths and archives stale drafts. No LLM involved.</span>
        </div>
        <button type="button" onClick={estimate} disabled={loading || busy}>
          <Icon name="refresh" size={14} /> {loading ? 'Estimating…' : 'Re-estimate'}
        </button>
        <button type="button" className="primary" onClick={apply} disabled={!canApply}>
          <Icon name="layers" size={15} /> {busy ? 'Applying…' : 'Apply compaction'}
        </button>
      </div>

      {err && (
        <div className="alert error" role="alert">
          <Icon name="alert" size={15} /> {err}
        </div>
      )}

      {loading && !est && (
        <div className="loading-state" role="status">
          <span className="spinner" aria-hidden="true" /> Estimating compaction…
        </div>
      )}

      {est && (
        <>
          <div className="stats">
            <div className="stat"><strong>{est.verified_routes}</strong><span>verified routes</span></div>
            <div className="stat"><strong>{est.draft_routes}</strong><span>draft routes</span></div>
            <div className="stat"><strong>{est.clusters.length}</strong><span>merge clusters</span></div>
            <div className="stat"><strong>{est.stale_ids.length}</strong><span>stale drafts</span></div>
            <div className="stat"><strong>{est.estimated_tokens_saved}</strong><span>est. tokens saved</span></div>
          </div>

          {empty ? (
            <EmptyState image="/brand/empty-compact.png" title="Nothing to compact yet" size="sm">
              <p className="muted">
                Verified duplicates and stale drafts will show up here. Verify more routes with evidence to build merge clusters.
              </p>
            </EmptyState>
          ) : (
            <>
              <div className="section-title"><Icon name="layers" size={14} /> Clusters <span className="count">{est.clusters.length}</span></div>
              {est.clusters.map((c) => (
                <div key={c.key} className="cluster-card">
                  <div className="row">
                    <Pill color="#a78bfa">{c.task_type}</Pill>
                    {c.stack.map((s) => <span key={s} className="tag">{s}</span>)}
                    <span className="muted">{c.route_ids.length} routes</span>
                  </div>
                  <div className="muted">Canonical <strong className="mono">{c.canonical}</strong> — {c.reason}</div>
                </div>
              ))}
              {est.clusters.length === 0 && <p className="muted">No verified duplicates to merge.</p>}

              <div className="section-title"><Icon name="clock" size={14} /> Stale drafts <span className="count">{est.stale_ids.length}</span></div>
              {est.stale_ids.length === 0 ? (
                <p className="muted">None.</p>
              ) : (
                <div className="row wrap">
                  {est.stale_ids.map((id) => <span key={id} className="tag mono">{id}</span>)}
                </div>
              )}
            </>
          )}
        </>
      )}

      {applied && (
        <>
          <div className="section-title"><Icon name="check" size={14} /> Applied</div>
          <div className="alert success" role="status">
            <Icon name="check" size={15} /> {applied.paths_created.length} paths created,{' '}
            {applied.archived_ids.length + applied.stale_archived_ids.length} routes archived.
          </div>
          {applied.paths_created.map((p) => (
            <button type="button" key={p.id} className="hit" onClick={() => onOpen(p.route_ids[0])}>
              <span className="hit-head">
                <strong>{p.title}</strong>
                <span className="tag mono">{p.id}</span>
              </span>
            </button>
          ))}
        </>
      )}
    </div>
  )
}

function PathPanel({ path, onClose, onOpenRoute }) {
  if (!path) return null
  return (
    <Drawer label="Knowledge path details" onClose={onClose}>
      <div className="drawer-head">
        <div className="drawer-heading">
          <span className="eyebrow">Knowledge path</span>
          <strong className="mono">{path.id}</strong>
        </div>
        <button type="button" className="icon-btn" aria-label="Close path details" onClick={onClose}>
          <Icon name="close" />
        </button>
      </div>
      <div className="drawer-body">
        <div className="row">
          <Pill color="#a78bfa">knowledge path</Pill>
          <span className="muted">v{path.version}</span>
        </div>
        <h2>{path.title}</h2>
        <div className="meta-grid">
          <div className="meta-cell"><span className="meta-label">task type</span><span>{path.task_type}</span></div>
          <div className="meta-cell"><span className="meta-label">stack</span><span>{path.stack.join(', ') || '—'}</span></div>
        </div>
        <span className="label">Routes</span>
        <div className="events">
          {path.route_ids.map((rid) => (
            <button type="button" key={rid} className="link-row" onClick={() => onOpenRoute(rid)}>
              <Icon name="routes" size={14} /> <span className="mono">{rid}</span>
            </button>
          ))}
        </div>
        <span className="label">Body</span>
        <pre className="body">{path.body}</pre>
      </div>
    </Drawer>
  )
}

const UNIVERSE_W = 1100
const UNIVERSE_H = 640
const UNIVERSE_CX = UNIVERSE_W / 2
const UNIVERSE_CY = UNIVERSE_H / 2
// Orbital rings follow the Context7 d3-force guide: per-node radial targets,
// collision radius and link distance, rendered by the app's own SVG transform.
const UNIVERSE_RINGS = {
  path: { rx: 140, ry: 86, order: 0 },
  verified: { rx: 205, ry: 128, order: 1 },
  testing: { rx: 270, ry: 170, order: 2 },
  draft: { rx: 330, ry: 210, order: 3 },
  stale: { rx: 385, ry: 250, order: 4 },
  archived: { rx: 430, ry: 282, order: 5 },
}

function universeRing(n) {
  if (n.kind === 'path') return UNIVERSE_RINGS.path
  return UNIVERSE_RINGS[n.status] || UNIVERSE_RINGS.draft
}

function universeRadius(n) {
  if (n.kind === 'path') return 17 + Math.min(4, (n.uses || 0) * 0.5)
  const score = Number.isFinite(Number(n.score)) ? Math.max(0, Math.min(1, Number(n.score))) : 0
  return 10 + Math.min(8, (n.uses || 0) * 1.3) + score * 2.5 + (n.pinned ? 1.5 : 0)
}

function universeEdgePath(a, b, kind) {
  const dx = b.x - a.x
  const dy = b.y - a.y
  const bend = kind === 'derived_from' ? 0.2 : kind === 'merged_into' ? -0.16 : 0.075
  const cx = (a.x + b.x) / 2 - dy * bend
  const cy = (a.y + b.y) / 2 + dx * bend
  return `M ${a.x.toFixed(1)} ${a.y.toFixed(1)} Q ${cx.toFixed(1)} ${cy.toFixed(1)} ${b.x.toFixed(1)} ${b.y.toFixed(1)}`
}

function makeUniverseStars() {
  let seed = 20261230
  const rnd = () => {
    seed = (seed * 1664525 + 1013904223) >>> 0
    return seed / 4294967296
  }
  return Array.from({ length: 110 }, () => ({
    x: Math.round(rnd() * UNIVERSE_W * 10) / 10,
    y: Math.round(rnd() * UNIVERSE_H * 10) / 10,
    r: Math.round((0.45 + rnd() * 1.35) * 10) / 10,
    delay: Math.round(rnd() * 50) / 10,
    duration: Math.round((2.4 + rnd() * 3.2) * 10) / 10,
    opacity: Math.round((0.22 + rnd() * 0.55) * 100) / 100,
  }))
}

function Universe({ graph, paths, onOpenRoute, onOpenPath }) {
  const W = UNIVERSE_W
  const H = UNIVERSE_H
  const [statusFilter, setStatusFilter] = useState('all')
  const [edgeFilter, setEdgeFilter] = useState('all')
  const [search, setSearch] = useState('')
  const [windowDays, setWindowDays] = useState(0)
  const [focusId, setFocusId] = useState(null)
  const [view, setView] = useState({ scale: 1, tx: 0, ty: 0 })
  const dragRef = useRef(null)
  const canvasRef = useRef(null)

  const cutoff = windowDays > 0 ? Date.now() - windowDays * 86400000 : null
  const visible = useMemo(() => {
    const q = search.trim().toLowerCase()
    const keep = new Set()
    const nodes = graph.nodes.filter((n) => {
      if (statusFilter !== 'all' && n.status !== statusFilter) return false
      if (q && !n.label.toLowerCase().includes(q) && !n.id.toLowerCase().includes(q)) return false
      if (cutoff && n.ts) {
        const t = Date.parse(n.ts)
        if (!Number.isNaN(t) && t < cutoff) return false
      }
      keep.add(n.id)
      return true
    })
    let edges = graph.edges.filter((e) => keep.has(e.source) && keep.has(e.target))
    if (edgeFilter !== 'all') edges = edges.filter((e) => e.kind === edgeFilter)
    return { nodes, edges }
  }, [graph, statusFilter, edgeFilter, search, cutoff])

  const stars = useMemo(() => makeUniverseStars(), [])

  const layout = useMemo(() => {
    const nodes = visible.nodes.map((n) => ({
      ...n,
      ring: universeRing(n),
      r: universeRadius(n),
      x: UNIVERSE_CX,
      y: UNIVERSE_CY,
    }))
    // Seed each orbital ring evenly around its ellipse.
    const ringGroups = new Map()
    for (const n of nodes) {
      const key = n.kind === 'path' ? 'path' : n.status
      if (!ringGroups.has(key)) ringGroups.set(key, [])
      ringGroups.get(key).push(n)
    }
    for (const [key, list] of ringGroups) {
      const ring = UNIVERSE_RINGS[key] || UNIVERSE_RINGS.draft
      list.forEach((n, i) => {
        const angle = -Math.PI / 2 + (i / Math.max(1, list.length)) * Math.PI * 2 + ring.order * 0.37
        n.x = UNIVERSE_CX + Math.cos(angle) * ring.rx * 0.92
        n.y = UNIVERSE_CY + Math.sin(angle) * ring.ry * 0.92
      })
    }
    const idx = new Map(nodes.map((n, i) => [n.id, i]))
    const edges = visible.edges
      .filter((e) => idx.has(e.source) && idx.has(e.target))
      .map((e) => ({ ...e, a: idx.get(e.source), b: idx.get(e.target) }))
    const k = Math.sqrt((W * H) / Math.max(1, nodes.length)) * 0.45
    let temp = 80
    for (let it = 0; it < 260; it++) {
      for (let i = 0; i < nodes.length; i++) {
        const ni = nodes[i]
        let fx = 0
        let fy = 0
        for (let j = 0; j < nodes.length; j++) {
          if (i === j) continue
          const nj = nodes[j]
          const dx = ni.x - nj.x
          const dy = ni.y - nj.y
          const d = Math.max(10, Math.hypot(dx, dy))
          const minD = ni.r + nj.r + 20
          if (d < minD) {
            const push = ((minD - d) / d) * 0.9
            fx += dx * push
            fy += dy * push
          }
          const rep = ((k * k) / d) * 0.32
          fx += (dx / d) * rep
          fy += (dy / d) * rep
        }
        for (const e of edges) {
          if (e.a !== i && e.b !== i) continue
          const j = e.a === i ? e.b : e.a
          const dx = ni.x - nodes[j].x
          const dy = ni.y - nodes[j].y
          const d = Math.max(10, Math.hypot(dx, dy))
          const target = e.kind === 'derived_from' ? 82 : e.kind === 'merged_into' ? 110 : 124
          const strength = e.kind === 'derived_from' ? 0.11 : e.kind === 'merged_into' ? 0.07 : 0.025
          const pull = (d - target) * strength
          fx -= (dx / d) * pull
          fy -= (dy / d) * pull
        }
        // Radial force toward this node's planetary orbit ellipse.
        const angle = Math.atan2(
          (ni.y - UNIVERSE_CY) / Math.max(1, ni.ring.ry),
          (ni.x - UNIVERSE_CX) / Math.max(1, ni.ring.rx)
        )
        const tx = UNIVERSE_CX + Math.cos(angle) * ni.ring.rx
        const ty = UNIVERSE_CY + Math.sin(angle) * ni.ring.ry
        fx += (tx - ni.x) * 0.04
        fy += (ty - ni.y) * 0.04
        fx += (UNIVERSE_CX - ni.x) * 0.0015
        fy += (UNIVERSE_CY - ni.y) * 0.0015
        const len = Math.max(1, Math.hypot(fx, fy))
        ni.x = Math.min(W - 36, Math.max(36, ni.x + (fx / len) * Math.min(len, temp)))
        ni.y = Math.min(H - 32, Math.max(32, ni.y + (fy / len) * Math.min(len, temp)))
      }
      temp *= 0.965
    }
    return { nodes, edges }
  }, [visible, W, H])

  const usedRings = useMemo(() => {
    const map = new Map()
    for (const n of layout.nodes) {
      if (!map.has(n.ring.order)) map.set(n.ring.order, n.ring)
    }
    return [...map.values()].sort((a, b) => a.order - b.order)
  }, [layout])

  const focusSet = useMemo(() => {
    if (!focusId) return null
    const adj = new Map()
    for (const e of layout.edges) {
      if (!adj.has(e.a)) adj.set(e.a, [])
      if (!adj.has(e.b)) adj.set(e.b, [])
      adj.get(e.a).push(e.b)
      adj.get(e.b).push(e.a)
    }
    const start = layout.nodes.findIndex((n) => n.id === focusId)
    if (start < 0) return null
    const set = new Set([start])
    let frontier = [start]
    for (let hop = 0; hop < 2; hop++) {
      const next = []
      for (const cur of frontier) for (const nb of adj.get(cur) || []) if (!set.has(nb)) { set.add(nb); next.push(nb) }
      frontier = next
    }
    return set
  }, [focusId, layout])

  const hasNodes = graph.nodes.length > 0

  useEffect(() => {
    const el = canvasRef.current
    if (!el) return
    const onWheel = (e) => {
      if (!e.target.closest || !e.target.closest('svg')) return
      e.preventDefault()
      const factor = e.deltaY < 0 ? 1.12 : 0.89
      setView((v) => ({ ...v, scale: Math.min(4, Math.max(0.35, v.scale * factor)) }))
    }
    el.addEventListener('wheel', onWheel, { passive: false })
    return () => el.removeEventListener('wheel', onWheel)
  }, [hasNodes])

  const onPointerDown = (e) => {
    if (e.pointerType === 'mouse' && e.button !== 0) return
    if (e.target.closest && e.target.closest('.node')) return
    dragRef.current = { x: e.clientX, y: e.clientY, tx: view.tx, ty: view.ty, pointerId: e.pointerId }
    e.currentTarget.setPointerCapture?.(e.pointerId)
  }
  const onPointerMove = (e) => {
    const d = dragRef.current
    if (!d || d.pointerId !== e.pointerId) return
    setView((v) => ({ ...v, tx: d.tx + (e.clientX - d.x), ty: d.ty + (e.clientY - d.y) }))
  }
  const stopDrag = () => { dragRef.current = null }

  const statuses = ['all', 'draft', 'testing', 'verified', 'stale', 'archived', 'path']
  const edgeKinds = ['all', 'similar_to', 'derived_from', 'merged_into']
  const focusNode = focusId ? layout.nodes.find((n) => n.id === focusId) : null
  // `paths` is kept in props for parity with graph payload; graph includes path nodes.
  void paths

  if (!hasNodes) {
    return (
      <EmptyState image="/brand/empty-universe.png" title="Your memory universe is empty">
        <p className="muted">
          Create routes and verify them. Similar routes connect automatically; compaction turns clusters into knowledge paths.
        </p>
      </EmptyState>
    )
  }

  return (
    <div className="universe">
      <div className="toolbar universe-bar">
        <div className="field field-grow">
          <label htmlFor="universe-search">Search nodes</label>
          <input
            id="universe-search"
            type="search"
            placeholder="Search label or id…"
            value={search}
            onChange={(e) => setSearch(e.target.value)}
          />
        </div>
        <div className="field">
          <label htmlFor="universe-status">Status</label>
          <select id="universe-status" value={statusFilter} onChange={(e) => setStatusFilter(e.target.value)}>
            {statuses.map((s) => <option key={s} value={s}>{s === 'all' ? 'All status' : s}</option>)}
          </select>
        </div>
        <div className="field">
          <label htmlFor="universe-edges">Edges</label>
          <select id="universe-edges" value={edgeFilter} onChange={(e) => setEdgeFilter(e.target.value)}>
            {edgeKinds.map((k) => <option key={k} value={k}>{k === 'all' ? 'All edges' : k}</option>)}
          </select>
        </div>
        <div className="field field-slider">
          <label htmlFor="universe-window">
            Time window <span className="muted">{windowDays === 0 ? 'all time' : `${windowDays}d`}</span>
          </label>
          <input
            id="universe-window"
            type="range"
            min="0"
            max="180"
            value={windowDays}
            onChange={(e) => setWindowDays(Number(e.target.value))}
          />
        </div>
        <button type="button" onClick={() => { setView({ scale: 1, tx: 0, ty: 0 }); setFocusId(null) }}>
          <Icon name="refresh" size={14} /> Reset view
        </button>
        {focusId && (
          <button type="button" onClick={() => setFocusId(null)}>
            <Icon name="close" size={14} /> Clear focus
          </button>
        )}
      </div>

      <div className="universe-canvas" ref={canvasRef}>
        {visible.nodes.length === 0 ? (
          <div className="empty-state-inline graph-empty">
            <Icon name="universe" size={24} />
            <p>No nodes match the current filters.</p>
            <button
              type="button"
              onClick={() => {
                setSearch('')
                setStatusFilter('all')
                setEdgeFilter('all')
                setWindowDays(0)
              }}
            >
              Clear filters
            </button>
          </div>
        ) : (
          <svg
            viewBox={`0 0 ${W} ${H}`}
            preserveAspectRatio="xMidYMid meet"
            role="group"
            aria-label={`Planetary route memory galaxy with ${layout.nodes.length} nodes and ${layout.edges.length} edges`}
            onPointerDown={onPointerDown}
            onPointerMove={onPointerMove}
            onPointerUp={stopDrag}
            onPointerCancel={stopDrag}
            onPointerLeave={stopDrag}
          >
            <title>Memory Universe galaxy</title>
            <desc>
              Live planetary map of routes and knowledge paths. Orbit rings group nodes by status; routes are planets, knowledge
              paths are ringed planets, and usage adds moons. Click a node to open details, press Space to focus its two-hop
              neighborhood. Drag to pan and scroll to zoom.
            </desc>
            <defs>
              {Object.entries(COLORS).map(([key, color]) => (
                <React.Fragment key={key}>
                  <radialGradient id={`planet-${key}`} cx="32%" cy="28%" r="78%">
                    <stop offset="0%" stopColor="#ffffff" stopOpacity="0.95" />
                    <stop offset="28%" stopColor={color} stopOpacity="1" />
                    <stop offset="72%" stopColor={color} stopOpacity="0.78" />
                    <stop offset="100%" stopColor="#020617" stopOpacity="0.96" />
                  </radialGradient>
                  <radialGradient id={`halo-${key}`}>
                    <stop offset="0%" stopColor={color} stopOpacity="0.42" />
                    <stop offset="55%" stopColor={color} stopOpacity="0.12" />
                    <stop offset="100%" stopColor={color} stopOpacity="0" />
                  </radialGradient>
                </React.Fragment>
              ))}
              <radialGradient id="universe-core-glow">
                <stop offset="0%" stopColor="#e0f2fe" stopOpacity="0.95" />
                <stop offset="28%" stopColor="#38bdf8" stopOpacity="0.55" />
                <stop offset="65%" stopColor="#6366f1" stopOpacity="0.18" />
                <stop offset="100%" stopColor="#020617" stopOpacity="0" />
              </radialGradient>
              <radialGradient id="universe-star-glow">
                <stop offset="0%" stopColor="#bae6fd" stopOpacity="0.8" />
                <stop offset="100%" stopColor="#38bdf8" stopOpacity="0" />
              </radialGradient>
            </defs>
            <g transform={`translate(${view.tx} ${view.ty}) scale(${view.scale})`}>
              <g className="starfield" aria-hidden="true">
                {stars.map((s, i) => (
                  <circle
                    key={i}
                    className="star"
                    cx={s.x}
                    cy={s.y}
                    r={s.r}
                    style={{
                      animationDelay: `${s.delay}s`,
                      animationDuration: `${s.duration}s`,
                      opacity: s.opacity,
                    }}
                  />
                ))}
              </g>
              <g className="orbit-system" aria-hidden="true">
                {usedRings.map((ring, idx) => (
                  <ellipse
                    key={ring.order}
                    className={`orbit-ring orbit-ring-${idx % 4}`}
                    cx={UNIVERSE_CX}
                    cy={UNIVERSE_CY}
                    rx={ring.rx}
                    ry={ring.ry}
                  />
                ))}
              </g>
              <g className="memory-core" aria-hidden="true">
                <circle cx={UNIVERSE_CX} cy={UNIVERSE_CY} r="96" fill="url(#universe-core-glow)" />
                <circle cx={UNIVERSE_CX} cy={UNIVERSE_CY} r="34" fill="url(#universe-star-glow)" />
                <circle className="core-star" cx={UNIVERSE_CX} cy={UNIVERSE_CY} r="15" />
                <circle className="core-ring" cx={UNIVERSE_CX} cy={UNIVERSE_CY} r="28" />
                <path
                  className="core-spark"
                  d={`M ${UNIVERSE_CX - 44} ${UNIVERSE_CY} H ${UNIVERSE_CX + 44} M ${UNIVERSE_CX} ${UNIVERSE_CY - 44} V ${UNIVERSE_CY + 44}`}
                />
                <text className="core-label" x={UNIVERSE_CX} y={UNIVERSE_CY + 66}>
                  MEMORY CORE
                </text>
              </g>
              {layout.edges.map((e, i) => {
                const a = layout.nodes[e.a]
                const b = layout.nodes[e.b]
                const dim = focusSet && !(focusSet.has(e.a) && focusSet.has(e.b))
                const color =
                  e.kind === 'derived_from' ? '#a78bfa' : e.kind === 'merged_into' ? '#f59e0b' : '#64748b'
                return (
                  <path
                    key={i}
                    className={`edge edge-${e.kind}${e.kind === 'derived_from' ? ' edge-flow' : ''}`}
                    d={universeEdgePath(a, b, e.kind)}
                    fill="none"
                    stroke={color}
                    strokeWidth={e.kind === 'similar_to' ? 0.7 + Math.min(1.6, e.weight || 0) : 1.5}
                    strokeDasharray={e.kind === 'merged_into' ? '5 5' : undefined}
                    opacity={dim ? 0.1 : e.kind === 'similar_to' ? 0.42 : 0.7}
                  />
                )
              })}
              {layout.nodes.map((n, idx) => {
                const dim = focusSet && !focusSet.has(idx)
                const isPath = n.kind === 'path'
                const radius = n.r
                const color = COLORS[n.status] || '#64748b'
                const gradientKey = COLORS[n.status] ? n.status : 'draft'
                const tilt = ((idx * 47) % 70) - 35
                const moons = Math.min(3, Math.max(0, Math.round(n.uses || 0)))
                const labelBelow = n.y < 52
                const labelOnLeft = n.x > UNIVERSE_CX + 40
                const labelAnchor = labelBelow ? 'middle' : labelOnLeft ? 'end' : 'start'
                const rawLabelX = labelBelow
                  ? n.x
                  : n.x + (labelOnLeft ? -1 : 1) * (radius + 8)
                const labelX = Math.min(W - 8, Math.max(8, rawLabelX))
                const labelY = labelBelow
                  ? Math.min(H - 8, n.y + radius + 15)
                  : Math.min(H - 8, Math.max(16, n.y + 4))
                const open = () => {
                  if (isPath) onOpenPath(n.id)
                  else onOpenRoute(n.id)
                }
                return (
                  <g
                    key={n.id}
                    className={`node${isPath ? ' node-path' : ''}${focusId === n.id ? ' is-focused' : ''}`}
                    tabIndex={0}
                    role="button"
                    opacity={dim ? 0.16 : 1}
                    aria-label={`${isPath ? 'Knowledge path' : 'Route'}: ${n.label}. Status ${n.status}. Score ${Number(n.score).toFixed(3)}.`}
                    onClick={(e) => {
                      e.stopPropagation()
                      open()
                    }}
                    onDoubleClick={(e) => {
                      e.stopPropagation()
                      setFocusId(n.id)
                    }}
                    onKeyDown={(e) => {
                      if (e.key === 'Enter') {
                        e.preventDefault()
                        e.stopPropagation()
                        open()
                      } else if (e.key === ' ') {
                        e.preventDefault()
                        e.stopPropagation()
                        setFocusId((cur) => (cur === n.id ? null : n.id))
                      }
                    }}
                  >
                    <title>{`${n.label} — ${n.status} — score ${Number(n.score).toFixed(3)}`}</title>
                    <circle cx={n.x} cy={n.y} r={Math.max(20, radius + 10)} fill="transparent" />
                    <circle
                      className="planet-halo"
                      cx={n.x}
                      cy={n.y}
                      r={radius * 2.9}
                      fill={`url(#halo-${gradientKey})`}
                    />
                    {isPath && (
                      <ellipse
                        className="planet-ring"
                        cx={n.x}
                        cy={n.y}
                        rx={radius * 1.85}
                        ry={radius * 0.48}
                        transform={`rotate(${tilt} ${n.x} ${n.y})`}
                        stroke={color}
                      />
                    )}
                    {n.pinned && (
                      <circle className="planet-pin-ring" cx={n.x} cy={n.y} r={radius + 6} />
                    )}
                    <circle
                      className={`node-core${n.status === 'verified' ? ' node-pulse' : ''}${focusId === n.id ? ' is-focused' : ''}`}
                      cx={n.x}
                      cy={n.y}
                      r={radius}
                      fill={`url(#planet-${gradientKey})`}
                      stroke={color}
                      strokeOpacity="0.9"
                      strokeWidth={n.pinned ? 2 : 1.2}
                    />
                    <circle
                      className="planet-highlight"
                      cx={n.x - radius * 0.32}
                      cy={n.y - radius * 0.34}
                      r={Math.max(1.5, radius * 0.18)}
                    />
                    {Array.from({ length: moons }).map((_, mi) => {
                      const ang = (mi / Math.max(1, moons)) * Math.PI * 2 + idx * 0.7
                      const dist = radius + 8 + mi * 4
                      return (
                        <circle
                          key={mi}
                          className="planet-moon"
                          cx={n.x + Math.cos(ang) * dist}
                          cy={n.y + Math.sin(ang) * dist * 0.72}
                          r="1.7"
                        />
                      )
                    })}
                    <text className="node-label" x={labelX} y={labelY} textAnchor={labelAnchor}>
                      {n.label.slice(0, 34)}
                    </text>
                  </g>
                )
              })}
            </g>
          </svg>
        )}

        <div className="legend">
          {Object.entries(COLORS).map(([k, c]) => (
            <span key={k} className="legend-item"><i style={{ background: c }} />{k}</span>
          ))}
          <span className="legend-item"><i className="line-swatch" style={{ background: '#475569' }} />similar_to</span>
          <span className="legend-item"><i className="line-swatch" style={{ background: '#a78bfa' }} />derived_from</span>
          <span className="legend-item"><i className="line-swatch dashed" style={{ background: '#f59e0b' }} />merged_into</span>
        </div>
      </div>

      <div className="universe-foot">
        <span className="muted">
          <Icon name="universe" size={13} /> {layout.nodes.length} visible nodes · {layout.edges.length} edges
          {focusNode ? ` · focus: ${focusNode.label.slice(0, 40)} (2 hops)` : ''}
        </span>
        <span className="muted">Click = detail · Double-click or Space = focus 2 hops · Wheel = zoom · Drag = pan · Tab = cycle nodes</span>
      </div>
    </div>
  )
}

function LatencyBars({ recalls }) {
  const pts = recalls.slice(-10)
  const W = 640
  const H = 220
  const pad = { top: 24, right: 14, bottom: 32, left: 46 }
  const iw = W - pad.left - pad.right
  const ih = H - pad.top - pad.bottom
  const vals = pts.map((r) => Math.max(0, r.latency_us / 1000))
  const maxRaw = Math.max(0.1, ...vals)
  const maxMs = Math.max(0.1, niceCeil(maxRaw))
  const avgMs = vals.length ? vals.reduce((s, v) => s + v, 0) / vals.length : 0
  const step = iw / Math.max(1, pts.length)
  const barW = Math.min(30, Math.max(10, step * 0.5))
  const yOf = (ms) => pad.top + ih - (ms / maxMs) * ih
  const grid = [0, 0.5, 1].map((f) => maxMs * f)

  return (
    <svg
      className="latency-svg"
      viewBox={`0 0 ${W} ${H}`}
      role="img"
      aria-label={`Bar chart of recall latency for the last ${pts.length} queries. Average ${fmtMs(avgMs)}, maximum ${fmtMs(maxRaw)}.`}
    >
      {grid.map((g) => (
        <g key={g}>
          <line className="lat-grid" x1={pad.left} x2={W - pad.right} y1={yOf(g)} y2={yOf(g)} />
          <text className="lat-axis" x={pad.left - 8} y={yOf(g) + 3.5} textAnchor="end">
            {axisNum(g)}
          </text>
        </g>
      ))}
      <text className="lat-axis" x={pad.left - 8} y={pad.top - 10} textAnchor="end">
        ms
      </text>
      {pts.map((r, i) => {
        const ms = vals[i]
        const h = Math.max(2, (ms / maxMs) * ih)
        const x = pad.left + i * step + (step - barW) / 2
        return (
          <g key={r.id}>
            <title>{`${shortQuery(r.query, 80)} — ${fmtMs(ms)} · ${r.hits} hit${r.hits === 1 ? '' : 's'}`}</title>
            <rect className="lat-bar" x={x} y={pad.top + ih - h} width={barW} height={h} rx="3" />
            <text className="lat-value" x={x + barW / 2} y={pad.top + ih - h - 5} textAnchor="middle">
              {ms < 1 ? ms.toFixed(2) : ms.toFixed(1)}
            </text>
            <text className="lat-label" x={x + barW / 2} y={H - 12} textAnchor="middle">
              #{i + 1}
            </text>
          </g>
        )
      })}
      {pts.length > 0 && (
        <>
          <line className="lat-avg" x1={pad.left} x2={W - pad.right} y1={yOf(avgMs)} y2={yOf(avgMs)} />
          <text className="lat-avg-label" x={W - pad.right} y={13} textAnchor="end">
            avg {axisNum(avgMs)} ms
          </text>
        </>
      )}
    </svg>
  )
}

function P95TrendChart({ days }) {
  if (!days || days.length === 0) {
    return (
      <div className="empty-state-inline">
        <p>No daily latency telemetry yet. Run a recall or benchmark to start the trend.</p>
      </div>
    )
  }
  const W = 640
  const H = 220
  const pad = { top: 24, right: 16, bottom: 32, left: 46 }
  const iw = W - pad.left - pad.right
  const ih = H - pad.top - pad.bottom
  const p95 = days.map((d) => Math.max(0, Number(d.p95_latency_ms) || 0))
  const avg = days.map((d) => Math.max(0, Number(d.avg_latency_ms) || 0))
  const maxMs = Math.max(0.1, niceCeil(Math.max(0.1, ...p95, ...avg)))
  const xOf = (i) => pad.left + (days.length === 1 ? iw / 2 : (i / (days.length - 1)) * iw)
  const yOf = (ms) => pad.top + ih - (ms / maxMs) * ih
  const p95Line = p95.map((v, i) => `${xOf(i)},${yOf(v)}`).join(' ')
  const avgLine = avg.map((v, i) => `${xOf(i)},${yOf(v)}`).join(' ')
  const grid = [0, 0.5, 1].map((f) => maxMs * f)
  const first = p95[0]
  const latest = p95[p95.length - 1]
  const peak = Math.max(...p95)
  const labelEvery = Math.max(1, Math.ceil(days.length / 6))

  return (
    <>
      <svg
        className="latency-svg"
        viewBox={`0 0 ${W} ${H}`}
        role="img"
        aria-label={`Daily p95 recall latency trend over ${days.length} day${days.length === 1 ? '' : 's'}. First ${fmtMs(first)}, latest ${fmtMs(latest)}, peak ${fmtMs(peak)}.`}
      >
        {grid.map((g) => (
          <g key={g}>
            <line className="lat-grid" x1={pad.left} x2={W - pad.right} y1={yOf(g)} y2={yOf(g)} />
            <text className="lat-axis" x={pad.left - 8} y={yOf(g) + 3.5} textAnchor="end">
              {axisNum(g)}
            </text>
          </g>
        ))}
        <text className="lat-axis" x={pad.left - 8} y={pad.top - 10} textAnchor="end">
          ms
        </text>
        {days.length > 1 && (
          <>
            <polyline className="trend-avg" points={avgLine} />
            <polyline className="trend-p95" points={p95Line} />
          </>
        )}
        {days.map((d, i) => {
          const showLabel = i === 0 || i === days.length - 1 || i % labelEvery === 0
          return (
            <g key={d.day}>
              <title>{`${d.day} — p95 ${fmtMs(p95[i])} · avg ${fmtMs(avg[i])} · ${fmtInt(d.recalls)} recall${d.recalls === 1 ? '' : 's'}`}</title>
              <circle className="trend-dot trend-dot-avg" cx={xOf(i)} cy={yOf(avg[i])} r="2.5" />
              <circle className="trend-dot" cx={xOf(i)} cy={yOf(p95[i])} r="3.5" />
              {showLabel && (
                <text className="lat-label" x={xOf(i)} y={H - 12} textAnchor="middle">
                  {String(d.day || '').slice(5)}
                </text>
              )}
            </g>
          )
        })}
      </svg>
      <details className="trend-details">
        <summary>Daily values table</summary>
        <div className="table-wrap">
          <table className="data-table">
            <caption className="sr-only">Daily average and p95 recall latency</caption>
            <thead>
              <tr>
                <th scope="col">Day</th>
                <th scope="col" className="num">Recalls</th>
                <th scope="col" className="num">Avg</th>
                <th scope="col" className="num">p95</th>
              </tr>
            </thead>
            <tbody>
              {days.map((d) => (
                <tr key={d.day}>
                  <td className="nowrap">{d.day}</td>
                  <td className="num mono">{fmtInt(d.recalls)}</td>
                  <td className="num mono">{fmtMs(d.avg_latency_ms)}</td>
                  <td className="num mono">{fmtMs(d.p95_latency_ms)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </details>
    </>
  )
}

function ImpactPanel({ routes, onNew }) {
  const [data, setData] = useState(null)
  const [loading, setLoading] = useState(true)
  const [err, setErr] = useState('')
  const [note, setNote] = useState('')
  const [bench, setBench] = useState(null)
  const routeCount = routes.length

  const load = async () => {
    try {
      setErr('')
      setData(await api('/impact'))
    } catch (e) {
      setErr(e.message)
    } finally {
      setLoading(false)
    }
  }

  useEffect(() => {
    load()
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [routeCount])

  const runBenchmark = async () => {
    if (bench) return
    setErr('')
    setNote('')
    try {
      const rl = await api('/routes')
      const active = (rl.routes || []).filter((r) => r.status !== 'archived')
      const ordered = [...active]
        .sort((a, b) => (a.status === 'verified' ? 0 : 1) - (b.status === 'verified' ? 0 : 1))
        .slice(0, 12)
      if (ordered.length === 0) {
        setNote('No active routes to measure yet. Create a route first.')
        return
      }
      setBench({ done: 0, total: ordered.length })
      for (let i = 0; i < ordered.length; i++) {
        const r = ordered[i]
        await api('/recall', {
          method: 'POST',
          body: JSON.stringify({
            query: r.problem_sig,
            persona: r.persona?.[0] || null,
            budget_tokens: 4000,
          }),
        })
        setBench({ done: i + 1, total: ordered.length })
      }
      await load()
      setNote(`Measured ${ordered.length} recall queries against ${active.length} active routes (budget 4,000 tokens).`)
    } catch (e) {
      setErr(e.message)
    } finally {
      setBench(null)
    }
  }

  if (loading && !data) {
    return (
      <div className="loading-state" role="status">
        <span className="spinner" aria-hidden="true" /> Loading impact report…
      </div>
    )
  }

  const d = data
  const recent = d?.recent?.slice(-10) || []
  const zeroRecalls = !d || d.recalls === 0
  const noRoutes = !d || d.active_routes === 0

  return (
    <div className="panel impact">
      <div className="toolbar">
        <div className="field-grow toolbar-text">
          <strong>Impact — context saved and recall speed</strong>
          <span className="muted">
            {d
              ? `${fmtInt(d.recalls)} recalls logged (${fmtInt(d.hit_recalls)} with hits) · ${fmtInt(d.active_routes)} active routes · ${fmtInt(d.library_tokens)} library tokens · ${fmtInt(d.paths)} paths`
              : 'Loading…'}
          </span>
        </div>
        <button type="button" onClick={load} disabled={loading || !!bench}>
          <Icon name="refresh" size={14} /> Refresh
        </button>
        <button type="button" className="primary" onClick={runBenchmark} disabled={!!bench || noRoutes}>
          {bench ? (
            <>
              <span className="spinner" aria-hidden="true" /> Measuring {bench.done}/{bench.total}…
            </>
          ) : (
            <>
              <Icon name="play" size={13} /> Run benchmark
            </>
          )}
        </button>
      </div>

      {err && (
        <div className="alert error" role="alert">
          <Icon name="alert" size={15} /> {err}
        </div>
      )}
      {note && (
        <div className="alert success" role="status">
          <Icon name="check" size={15} /> {note}
        </div>
      )}

      {zeroRecalls ? (
        <EmptyState image="/brand/empty-recall.png" title="Measure your token savings" size="sm">
          <p className="muted">
            Every recall on this machine is logged locally with its token usage and latency. Run a benchmark to query your
            current routes and see how much context SmartToken saves compared with loading the whole library.
          </p>
          <div className="empty-actions">
            {noRoutes ? (
              <button type="button" className="primary" onClick={onNew}>
                <Icon name="plus" size={15} /> Create first route
              </button>
            ) : (
              <button type="button" className="primary" onClick={runBenchmark} disabled={!!bench}>
                {bench ? <span className="spinner" aria-hidden="true" /> : <Icon name="play" size={13} />}
                {bench ? `Measuring ${bench.done}/${bench.total}…` : `Run benchmark on ${d.active_routes} routes`}
              </button>
            )}
          </div>
        </EmptyState>
      ) : (
        <>
          <div className="kpi-grid">
            <div className="kpi-card is-accent">
              <span className="kpi-label">Tokens saved</span>
              <strong className="kpi-value">{fmtInt(d.tokens_saved)}</strong>
              <span className="kpi-sub">
                {d.savings_pct.toFixed(1)}% of baseline
                {d.context_reduction_x > 0 ? ` · ${d.context_reduction_x.toFixed(1)}× smaller context` : ' · no hit calls yet'}
              </span>
            </div>
            <div className="kpi-card">
              <span className="kpi-label">Avg recall latency</span>
              <strong className="kpi-value">{fmtMs(d.avg_latency_ms)}</strong>
              <span className="kpi-sub">
                p50 {fmtMs(d.p50_latency_ms)} · p95 {fmtMs(d.p95_latency_ms)} · {fmtInt(d.recalls)} recalls
              </span>
            </div>
            <div className="kpi-card">
              <span className="kpi-label">
                Est. read time saved <span className="tag estimate">estimate</span>
              </span>
              <strong className="kpi-value">{fmtMs(d.est_read_ms_saved)}</strong>
              <span className="kpi-sub">
                baseline {fmtMs(d.est_read_ms_baseline)} at {fmtInt(d.assumed_tokens_per_sec)} tok/s vs measured recall{' '}
                {fmtMs(d.est_read_ms_recall)}
              </span>
            </div>
            <div className="kpi-card">
              <span className="kpi-label">
                Context lookup speedup <span className="tag estimate">estimate</span>
              </span>
              <strong className="kpi-value">
                {d.est_speedup_x > 0
                  ? `${d.est_speedup_x >= 10 ? fmtInt(d.est_speedup_x) : d.est_speedup_x.toFixed(1)}×`
                  : '—'}
              </strong>
              <span className="kpi-sub">estimated library read time ÷ measured recall time</span>
            </div>
          </div>

          <div className="chart-grid">
            <figure className="chart-card">
              <figcaption>
                <div className="chart-head">
                  <div>
                    <h3>Context per recall</h3>
                    <p className="muted">Tokens returned vs tokens saved against loading the full active library.</p>
                  </div>
                  <div className="legend">
                    <span className="legend-item">
                      <i style={{ background: 'var(--accent)' }} /> used
                    </span>
                    <span className="legend-item">
                      <i style={{ background: 'var(--success)' }} /> saved
                    </span>
                  </div>
                </div>
              </figcaption>
              {recent.length === 0 ? (
                <div className="empty-state-inline">
                  <p>No recalls logged yet.</p>
                </div>
              ) : (
                <div
                  className="savings-bars"
                  role="img"
                  aria-label={`Stacked bars for the last ${recent.length} recalls showing tokens used versus tokens saved against the full library. Exact values are listed in the recent recalls table below.`}
                >
                  {recent.map((r) => {
                    const hit = r.hits > 0
                    const base = Math.max(r.baseline_tokens, r.tokens_used, 1)
                    const usedPct = hit ? Math.min(100, (r.tokens_used / base) * 100) : 0
                    const saved = hit ? Math.max(0, r.baseline_tokens - r.tokens_used) : 0
                    const savedPct = hit ? Math.max(0, 100 - usedPct) : 0
                    return (
                      <div className="savings-row" key={r.id}>
                        <span className="savings-label" title={r.query}>
                          {shortQuery(r.query, 34)}
                        </span>
                        <div className="savings-track" aria-hidden="true">
                          {hit ? (
                            <>
                              <div className="savings-used" style={{ width: `${usedPct}%` }} />
                              <div className="savings-saved" style={{ width: `${savedPct}%` }} />
                            </>
                          ) : (
                            <div className="savings-miss">no match</div>
                          )}
                        </div>
                        <span className="savings-value mono">
                          {hit ? (
                            <>
                              {fmtInt(r.tokens_used)} / {fmtInt(r.baseline_tokens)}
                              <span className="savings-value-sep"> saved </span>
                              <span className="saved-pos">+{fmtInt(saved)}</span>
                            </>
                          ) : (
                            <span className="muted">0 hits · {fmtMs(r.latency_us / 1000)}</span>
                          )}
                        </span>
                      </div>
                    )
                  })}
                </div>
              )}
              <p className="chart-note">
                Each track = the full active library at that recall (used + saved). Labels show used / library · tokens
                saved.
              </p>
            </figure>

            <figure className="chart-card">
              <figcaption>
                <div className="chart-head">
                  <div>
                    <h3>Recall latency (measured)</h3>
                    <p className="muted">Engine time per recall. Hover a bar for its query; exact values are in the table.</p>
                  </div>
                </div>
              </figcaption>
              <LatencyBars recalls={recent} />
              <p className="chart-note">
                Measured inside the store; excludes HTTP and browser overhead. Dashed line = average of the calls shown.
              </p>
            </figure>
          </div>

          <figure className="chart-card">
            <figcaption>
              <div className="chart-head">
                <div>
                  <h3>P95 latency trend</h3>
                  <p className="muted">Daily p95 recall latency from local telemetry, last {(d.daily || []).length} day(s).</p>
                </div>
                <div className="legend">
                  <span className="legend-item">
                    <i style={{ background: 'var(--accent)' }} /> p95
                  </span>
                  <span className="legend-item">
                    <i style={{ background: 'var(--warning)' }} /> avg
                  </span>
                </div>
              </div>
            </figcaption>
            <P95TrendChart days={d.daily || []} />
            <p className="chart-note">
              Measured engine time per recall. Exact daily values are available in the daily values table above.
            </p>
          </figure>

          <section aria-label="Recent recall telemetry">
            <div className="section-title">
              <Icon name="clock" size={14} /> Recent recalls <span className="count">{recent.length}</span>
            </div>
            <div className="table-wrap">
              <table className="data-table">
                <caption className="sr-only">Recent recall calls with token usage, savings and latency</caption>
                <thead>
                  <tr>
                    <th scope="col">Query</th>
                    <th scope="col">Persona</th>
                    <th scope="col" className="num">Used</th>
                    <th scope="col" className="num">Library</th>
                    <th scope="col" className="num">Saved</th>
                    <th scope="col" className="num">Hits</th>
                    <th scope="col" className="num" title="Scored candidates (full scan or FTS5 + dense prefilter)">Candidates</th>
                    <th scope="col" className="num">Latency</th>
                    <th scope="col">When</th>
                  </tr>
                </thead>
                <tbody>
                  {[...recent].reverse().map((r) => {
                    const hit = r.hits > 0
                    const saved = hit ? Math.max(0, r.baseline_tokens - r.tokens_used) : 0
                    return (
                      <tr key={r.id}>
                        <td className="query-cell" title={r.query}>
                          {shortQuery(r.query, 40)}
                        </td>
                        <td>{r.persona || '—'}</td>
                        <td className="num mono">{fmtInt(r.tokens_used)}</td>
                        <td className="num mono">{hit ? fmtInt(r.baseline_tokens) : '—'}</td>
                        <td className="num mono saved">{hit ? `+${fmtInt(saved)}` : '0'}</td>
                        <td className="num mono">{r.hits}</td>
                        <td
                          className="num mono"
                          title={
                            r.prefilter_candidates != null
                              ? `${r.prefilter_candidates} prefilter candidates${r.top_route ? ` · top ${r.top_route}` : ''}`
                              : 'Full-scan path'
                          }
                        >
                          {r.candidates}
                        </td>
                        <td className="num mono">{fmtMs(r.latency_us / 1000)}</td>
                        <td className="muted nowrap">{fmtClock(r.created_at)}</td>
                      </tr>
                    )
                  })}
                </tbody>
              </table>
            </div>
          </section>

          <section aria-label="Eval run history">
            <div className="section-title">
              <Icon name="chart" size={14} /> Eval history <span className="count">{(d.eval_history || []).length}</span>
            </div>
            {(d.eval_history || []).length === 0 ? (
              <div className="empty-state-inline">
                <p>
                  No eval runs stored yet. Run <code>smarttoken eval --file evals/golden.json</code> to record retrieval
                  quality and latency history.
                </p>
              </div>
            ) : (
              <div className="table-wrap">
                <table className="data-table">
                  <caption className="sr-only">Stored eval runs with ranking quality, latency and gate status</caption>
                  <thead>
                    <tr>
                      <th scope="col">When</th>
                      <th scope="col" className="num">Cases</th>
                      <th scope="col" className="num">Pass@k</th>
                      <th scope="col" className="num">Pass^k</th>
                      <th scope="col" className="num">Precision@k</th>
                      <th scope="col" className="num">Recall@k</th>
                      <th scope="col" className="num">MRR</th>
                      <th scope="col" className="num">p50</th>
                      <th scope="col" className="num">p95</th>
                      <th scope="col">Gate</th>
                    </tr>
                  </thead>
                  <tbody>
                    {d.eval_history.map((run) => (
                      <tr key={run.id}>
                        <td className="muted nowrap">{fmtClock(run.ran_at)}</td>
                        <td className="num mono">{fmtInt(run.cases)}</td>
                        <td className="num mono">{Number(run.pass_at_k).toFixed(2)}</td>
                        <td className="num mono">{Number(run.pass_pow_k).toFixed(2)}</td>
                        <td className="num mono">{Number(run.mean_precision_at_k).toFixed(2)}</td>
                        <td className="num mono">{Number(run.mean_recall_at_k).toFixed(2)}</td>
                        <td className="num mono">{Number(run.mrr).toFixed(2)}</td>
                        <td className="num mono">{fmtMs(run.latency_p50_ms)}</td>
                        <td className="num mono">{fmtMs(run.latency_p95_ms)}</td>
                        <td>
                          <span className={`tag ${run.gate_passed ? 'gate-pass' : 'gate-fail'}`}>
                            {run.gate_passed ? 'PASS' : 'FAIL'}
                          </span>
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            )}
          </section>

          <p className="chart-note method">
            <strong>Method.</strong> Token counts use the same estimator as recall (characters ÷ 4 + 16). Baseline = every
            active route in this library at recall time; savings count only recalls that returned at least one hit. Read time
            assumes {fmtInt(d.assumed_tokens_per_sec)} tokens/s prefill; recall latency is measured engine time (no HTTP/UI
            overhead). Telemetry stays local in <code>.smarttoken/data/smarttoken.db</code>; queries containing secrets are
            logged as <code>[redacted]</code>.
          </p>
        </>
      )}
    </div>
  )
}

const GUIDE_WORKFLOWS = [
  {
    id: 'coding-loop',
    label: 'Coding loop',
    title: 'Autonomous coding loop',
    summary: 'Recall before coding, verify with real evidence, then record the outcome so the next recall ranks better.',
    steps: [
      {
        icon: 'recall',
        title: 'Recall',
        detail: 'Call suggest_routes for a compact top-3 shortlist, then recall_route for the selected full route.',
        code: 'suggest_routes → recall_route',
      },
      {
        icon: 'routes',
        title: 'Implement',
        detail: 'Reuse the route steps and verify_cmd; adapt to the current repository and stack.',
        code: 'smarttoken route find "..."',
      },
      {
        icon: 'check',
        title: 'Verify with evidence',
        detail: 'Run the verification command and capture command, exit code, output excerpt or commit.',
        code: 'report_outcome({ id, kind: "verify", evidence })',
      },
      {
        icon: 'chart',
        title: 'Learn & gate',
        detail: 'Events update outcome stats and decayed confidence; eval keeps ranking quality honest.',
        code: 'route evolve · eval --gate',
      },
    ],
    loop: 'Outcome events feed the next recall score and confidence decay. Unverified work stays a draft; a human or evidence gate promotes it.',
  },
  {
    id: 'hook-lifecycle',
    label: 'Hook lifecycle',
    title: 'Session hook lifecycle',
    summary: 'Hooks are opt-in, profile-aware, bounded, and fail-open so an agent session never blocks on memory.',
    steps: [
      {
        icon: 'play',
        title: 'session-start',
        detail: 'Injects recalled routes for the current task before the agent starts coding. Enabled in every profile.',
        code: 'hook session-start --task "..." --budget 4000',
      },
      {
        icon: 'compact',
        title: 'pre-compact',
        detail: 'Emits up to 3 bounded routes so verified context survives context compaction.',
        code: 'hook pre-compact --task "..." --budget 2000',
      },
      {
        icon: 'recall',
        title: 'user-prompt',
        detail: 'Optional advisory top-3 metadata suggestions on user prompts (strict profile only).',
        code: 'SMARTTOKEN_HOOK_PROFILE=strict hook user-prompt',
      },
      {
        icon: 'archive',
        title: 'session-end',
        detail: 'Saves a draft route from the session payload; verification still requires evidence.',
        code: 'hook session-end --file payload.json',
      },
    ],
    loop: 'Profiles: minimal = session-start · standard adds session-end + pre-compact · strict adds user-prompt. Disable with SMARTTOKEN_DISABLED_HOOKS; timeout with SMARTTOKEN_HOOK_TIMEOUT_MS; preview with --dry-run.',
  },
  {
    id: 'eval-impact',
    label: 'Eval & Impact',
    title: 'Evidence-backed quality loop',
    summary: 'Golden evaluation gates ranking quality while local telemetry shows context saved and measured recall latency.',
    steps: [
      {
        icon: 'play',
        title: 'Run eval',
        detail: 'Reports precision@k, recall@k, MRR, pass@k, pass^k, measured latency p50/p95, tokens and evidence loss.',
        code: 'smarttoken eval --file evals/golden.json',
      },
      {
        icon: 'check',
        title: 'Gate regression',
        detail: 'Exits non-zero when ranked-quality metrics drop below the stored baseline.',
        code: 'smarttoken eval --gate evals/baseline.json',
      },
      {
        icon: 'chart',
        title: 'Inspect impact',
        detail: 'Local telemetry: tokens saved, latency p50/p95, daily p95 trend, recent recalls and eval history.',
        code: 'smarttoken impact',
      },
      {
        icon: 'layers',
        title: 'Retain & prune',
        detail: 'Keep the local database small with retention pruning; savings and read-time stay labeled as estimates.',
        code: 'smarttoken impact --prune-days 30',
      },
    ],
    loop: 'Latency is machine-dependent and not gated. Benchmark calls are synthetic, not real agent traffic; read-time and speedup assume 1,000 tokens/s prefill.',
  },
  {
    id: 'vault-coexistence',
    label: 'Vault & safety',
    title: 'Portable memory & safety checks',
    summary: 'Move verified routes between repositories or machines with integrity checks and merge-only imports.',
    steps: [
      {
        icon: 'routes',
        title: 'Export bundle',
        detail: 'Writes markdown routes/paths plus manifest.json with file list, sizes, SHA-256 hashes and version.',
        code: 'smarttoken vault export ./vault',
      },
      {
        icon: 'layers',
        title: 'Verify bundle',
        detail: 'Import validates manifest version, bounds, safe paths, file sizes, hashes and secret patterns before any write.',
        code: 'manifest.json · sha256 · scan_secrets',
      },
      {
        icon: 'check',
        title: 'Merge safely',
        detail: 'Adds new ids and skips existing ids by default; --overwrite updates only when asked. Never hard deletes.',
        code: 'smarttoken vault import ./vault',
      },
      {
        icon: 'pin',
        title: 'Diagnose',
        detail: 'Read-only doctor reports SQLite integrity, route↔FTS↔vector drift, DB size and prune hints.',
        code: 'smarttoken doctor',
      },
    ],
    loop: 'SmartToken coexists with ACS: it never writes ACS/9Router data. Use smarttoken acs preflight|install|sync|status|verify|uninstall for merge-only config integration.',
  },
]

const MCP_SNIPPET = `{
  "mcpServers": {
    "smarttoken": {
      "command": "smarttoken",
      "args": ["mcp"],
      "env": { "SMARTTOKEN_ROOT": "<repo>" }
    }
  }
}`

const AGENT_LOOP_SNIPPET = `1. suggest_routes({ query, persona })
2. recall_route({ query, budget_tokens })
3. implement route steps + verify_cmd
4. report_outcome({ id, kind: "verify", evidence })`

const HOOK_SNIPPET = `# Generated under .smarttoken/clients/hooks/
SMARTTOKEN_HOOK_PROFILE=standard \\
  smarttoken hook session-start --task "cors preflight" --budget 4000

smarttoken hook pre-compact --task "cors preflight" --budget 2000
SMARTTOKEN_HOOK_PROFILE=strict \\
  smarttoken hook user-prompt --prompt "cors preflight"`

const VAULT_CLI_SNIPPET = `smarttoken vault export ./vault --scope project
smarttoken vault import ./vault            # verify + merge
smarttoken eval --gate evals/baseline.json
smarttoken doctor`

const RUNTIME_CHECK_SNIPPET = `# Windows PowerShell
Get-Process smarttoken,smarttoken-desktop -ErrorAction SilentlyContinue
curl http://127.0.0.1:4317/api/v1/status

# CLI diagnostics (reads the local DB; no server needed)
smarttoken doctor`

function GuidesPanel({ status, online, isDesktop, onRefresh, onServerStopped }) {
  const [workflowId, setWorkflowId] = useState('coding-loop')
  const [confirmAction, setConfirmAction] = useState(null)
  const [controlBusy, setControlBusy] = useState('')
  const [runtimeNote, setRuntimeNote] = useState('')
  const [runtimeErr, setRuntimeErr] = useState('')
  const workflow = GUIDE_WORKFLOWS.find((w) => w.id === workflowId) || GUIDE_WORKFLOWS[0]

  const runtimeControl = async (action, body) => {
    setControlBusy(action)
    setRuntimeErr('')
    setRuntimeNote('')
    try {
      const res = await api(`/runtime/${action}`, {
        method: 'POST',
        ...(body ? { body: JSON.stringify(body) } : {}),
      })
      if (action === 'pause') {
        setRuntimeNote('Automation paused. Hooks, proxy and MCP retrieval now skip SmartToken; data stays intact.')
        await onRefresh?.()
      } else if (action === 'resume') {
        setRuntimeNote('Automation resumed.')
        await onRefresh?.()
      } else if (action === 'autostart') {
        setRuntimeNote(
          res.enabled
            ? 'Auto-start enabled. SmartToken starts hidden when you log in.'
            : 'Auto-start disabled. No login entry remains.'
        )
        await onRefresh?.()
      } else if (action === 'stop' || action === 'quit') {
        setRuntimeNote(action === 'stop' ? 'Server is stopping…' : 'Quitting SmartToken…')
        if (action === 'quit') {
          const tauri = typeof window !== 'undefined' ? window.__TAURI_INTERNALS__ : null
          if (tauri?.invoke) {
            try {
              await tauri.invoke('quit_app')
            } catch {
              /* fall back to window.close below */
            }
          } else if (typeof window !== 'undefined') {
            window.setTimeout(() => {
              try {
                window.close()
              } catch {
                /* browsers may block closing tabs not opened by script */
              }
            }, 300)
          }
        }
        window.setTimeout(() => {
          if (onServerStopped) onServerStopped()
          else onRefresh?.()
        }, 700)
      }
    } catch (e) {
      setRuntimeErr(e.message)
    } finally {
      setControlBusy('')
    }
  }

  const selectWorkflow = (id, focus = false) => {
    setWorkflowId(id)
    if (focus && typeof document !== 'undefined') {
      window.requestAnimationFrame(() => document.getElementById(`wf-tab-${id}`)?.focus())
    }
  }

  const onWorkflowKeyDown = (event) => {
    if (event.key !== 'ArrowRight' && event.key !== 'ArrowLeft') return
    event.preventDefault()
    const idx = GUIDE_WORKFLOWS.findIndex((w) => w.id === workflowId)
    const delta = event.key === 'ArrowRight' ? 1 : -1
    const next = GUIDE_WORKFLOWS[(idx + delta + GUIDE_WORKFLOWS.length) % GUIDE_WORKFLOWS.length]
    selectWorkflow(next.id, true)
  }

  return (
    <div className="panel guides">
      <div className="toolbar guides-hero">
        <div className="field-grow toolbar-text">
          <strong>Guides &amp; Documentation</strong>
          <span className="muted">Technical integration guides and autonomous agent workflows</span>
        </div>
        <div className="guides-hero-actions">
          <span className="tag guide-version">
            <Icon name="book" size={12} /> v0.2.0
          </span>
          <button type="button" onClick={onRefresh}>
            <Icon name="refresh" size={13} /> Check status
          </button>
        </div>
      </div>

      <section className="guide-section" aria-labelledby="runtime-heading">
        <div className="section-title" id="runtime-heading">
          <Icon name="clock" size={14} /> Runtime status
        </div>
        <div className="runtime-grid">
          <article
            className={`runtime-card ${
              online ? (status?.paused ? 'is-paused' : 'is-online') : 'is-offline'
            }`}
          >
            <div className="runtime-card-head">
              <span className="runtime-icon">
                <Icon name="layers" size={15} />
              </span>
              <div className="runtime-card-title">
                <h3>API server</h3>
                <span className="muted">
                  {online
                    ? status?.paused
                      ? 'Running · automation paused'
                      : 'Running · HTTP + GUI + /mcp'
                    : 'Not reachable'}
                </span>
              </div>
              <span className="runtime-badge">
                {online ? (status?.paused ? 'PAUSED' : 'LIVE') : 'DOWN'}
              </span>
            </div>
            {online && status ? (
              <dl className="runtime-meta">
                <div>
                  <dt>Version</dt>
                  <dd>{status.version}</dd>
                </div>
                <div>
                  <dt>PID</dt>
                  <dd>{status.runtime?.pid ?? '—'}</dd>
                </div>
                <div>
                  <dt>Started</dt>
                  <dd>{status.runtime?.started_at ? fmtClock(status.runtime.started_at) : '—'}</dd>
                </div>
                <div>
                  <dt>Uptime</dt>
                  <dd>{fmtUptime(status.runtime?.uptime_seconds)}</dd>
                </div>
                <div>
                  <dt>Workspace</dt>
                  <dd title={status.root}>{shortQuery(status.root, 44)}</dd>
                </div>
                <div>
                  <dt>Data</dt>
                  <dd>
                    {fmtInt(status.routes)} routes · {fmtInt(status.paths)} paths
                  </dd>
                </div>
              </dl>
            ) : (
              <p className="muted">
                Cannot reach <code>/api/v1/status</code>. Start it with <code>smarttoken serve --port 4317</code>.
              </p>
            )}
            <div className="runtime-actions" role="group" aria-label="Server controls">
              <button
                type="button"
                onClick={() => runtimeControl(status?.paused ? 'resume' : 'pause')}
                disabled={!online || !!controlBusy}
              >
                <Icon name={status?.paused ? 'play' : 'clock'} size={13} />{' '}
                {status?.paused ? 'Resume' : 'Pause'}
              </button>
              <button
                type="button"
                onClick={() => setConfirmAction('stop')}
                disabled={!online || !!controlBusy}
              >
                Stop server
              </button>
              <button
                type="button"
                className="danger-ghost"
                onClick={() => setConfirmAction('quit')}
                disabled={!online || !!controlBusy}
              >
                Quit
              </button>
            </div>
            <div className="runtime-autostart">
              <div className="runtime-autostart-copy">
                <strong>Start on login</strong>
                <span className="muted">
                  {status?.autostart?.enabled
                    ? `Enabled · ${shortQuery(status.autostart.path, 38)}`
                    : 'Disabled — auto-start off by default'}
                </span>
              </div>
              <button
                type="button"
                onClick={() =>
                  runtimeControl('autostart', { enabled: !status?.autostart?.enabled })
                }
                disabled={!online || !!controlBusy}
                aria-pressed={!!status?.autostart?.enabled}
              >
                {status?.autostart?.enabled ? 'Disable auto-start' : 'Enable auto-start'}
              </button>
            </div>
            <p className="guide-footnote muted">
              Health check from terminal: <code>curl http://127.0.0.1:4317/api/v1/status</code>
            </p>
          </article>

          <article className={`runtime-card ${isDesktop ? 'is-online' : 'is-neutral'}`}>
            <div className="runtime-card-head">
              <span className="runtime-icon">
                <Icon name="board" size={15} />
              </span>
              <div className="runtime-card-title">
                <h3>Interface</h3>
                <span className="muted">{isDesktop ? 'Desktop shell detected' : 'Web browser session'}</span>
              </div>
              <span className="runtime-badge">{isDesktop ? 'DESKTOP' : 'WEB'}</span>
            </div>
            <p className="muted">
              {isDesktop
                ? 'Running inside the Tauri desktop window; it still talks to the local API at 127.0.0.1:4317.'
                : 'Running in a browser tab served by smarttoken serve. The optional Tauri shell loads the same web/dist.'}
            </p>
            <ul className="guide-list">
              <li>Detected client-side via Tauri globals (<code>window.__TAURI_INTERNALS__</code>).</li>
              <li>
                CLI commands are one-shot; long-running processes are <code>serve</code>, <code>proxy</code>, and{' '}
                <code>mcp</code> (stdio).
              </li>
            </ul>
          </article>

          <article className="runtime-card is-neutral">
            <div className="runtime-card-head">
              <span className="runtime-icon">
                <Icon name="chart" size={15} />
              </span>
              <div className="runtime-card-title">
                <h3>CLI &amp; processes</h3>
                <span className="muted">On-demand commands</span>
              </div>
              <span className="runtime-badge">CLI</span>
            </div>
            <p className="muted">
              To confirm a running process or desktop shell from the terminal, use these checks. <code>doctor</code> checks
              local data integrity and does not require the server.
            </p>
            <div className="code-block">
              <CopyButton text={RUNTIME_CHECK_SNIPPET} label="Copy process checks" />
              <pre className="code">{RUNTIME_CHECK_SNIPPET}</pre>
            </div>
          </article>
        </div>
        {runtimeErr && (
          <div className="alert error" role="alert">
            <Icon name="alert" size={15} /> {runtimeErr}
          </div>
        )}
        {runtimeNote && (
          <div className="alert success" role="status">
            <Icon name="check" size={15} /> {runtimeNote}
          </div>
        )}
      </section>

      <section className="guide-section" aria-labelledby="workflow-heading">
        <div className="section-title" id="workflow-heading">
          <Icon name="layers" size={14} /> Workflow visualizer
        </div>
        <div className="workflow-switch" role="tablist" aria-label="Choose workflow">
          {GUIDE_WORKFLOWS.map((w) => (
            <button
              type="button"
              key={w.id}
              id={`wf-tab-${w.id}`}
              role="tab"
              aria-selected={workflowId === w.id}
              aria-controls="wf-panel"
              tabIndex={workflowId === w.id ? 0 : -1}
              className="workflow-tab"
              onClick={() => selectWorkflow(w.id)}
              onKeyDown={onWorkflowKeyDown}
            >
              {w.label}
            </button>
          ))}
        </div>
        <div
          className="workflow-card"
          id="wf-panel"
          role="tabpanel"
          aria-labelledby={`wf-tab-${workflow.id}`}
        >
          <div className="workflow-head">
            <h3>{workflow.title}</h3>
            <p className="muted">{workflow.summary}</p>
          </div>
          <ol className="workflow-steps" aria-label={`${workflow.title} steps`}>
            {workflow.steps.map((step) => (
              <li className="workflow-step" key={step.title}>
                <div className="workflow-node">
                  <span className="workflow-icon">
                    <Icon name={step.icon} size={16} />
                  </span>
                  <strong>{step.title}</strong>
                  <p>{step.detail}</p>
                  <code className="workflow-code">{step.code}</code>
                </div>
              </li>
            ))}
          </ol>
          <div className="workflow-loop" role="note">
            <Icon name="refresh" size={14} />
            <span>{workflow.loop}</span>
          </div>
        </div>
      </section>

      <section className="guide-section" aria-labelledby="integration-heading">
        <div className="section-title" id="integration-heading">
          <Icon name="book" size={14} /> Technical integration guides
        </div>
        <div className="guide-grid">
          <article className="guide-card">
            <div className="guide-card-head">
              <h3>MCP integration</h3>
              <span className="tag">stdio + HTTP</span>
            </div>
            <p className="muted">
              Register the stdio server in OpenCode, Claude Code, Codex, Antigravity, Cursor or Gemini CLI. The HTTP
              endpoint is <code>/mcp</code> on the local server; protect it with <code>SMARTTOKEN_TOKEN</code> when needed.
            </p>
            <div className="code-block">
              <CopyButton text={MCP_SNIPPET} label="Copy MCP config" />
              <pre className="code">{MCP_SNIPPET}</pre>
            </div>
            <ul className="guide-list">
              <li><code>suggest_routes</code> — top-3 metadata-only suggestions, re-verified against the store.</li>
              <li><code>recall_route</code> — full ranked routes packed within a token budget.</li>
              <li><code>save_route</code>, <code>report_outcome</code>, <code>get_route</code>, <code>list_routes</code>.</li>
            </ul>
          </article>

          <article className="guide-card">
            <div className="guide-card-head">
              <h3>Autonomous agent contract</h3>
              <span className="tag">evidence first</span>
            </div>
            <p className="muted">
              Keep the loop deterministic: recall before coding, adapt the route, verify with a real command, then
              report the outcome. Never promote a route without evidence.
            </p>
            <div className="code-block">
              <CopyButton text={AGENT_LOOP_SNIPPET} label="Copy agent loop" />
              <pre className="code">{AGENT_LOOP_SNIPPET}</pre>
            </div>
            <ul className="guide-list">
              <li>Agent proposes; engine validates; human decides on ambiguous changes.</li>
              <li>Secret patterns are rejected on write and redacted in recall telemetry.</li>
              <li><code>draft → testing → verified → stale → archived</code>; archive is reversible, never hard delete.</li>
            </ul>
          </article>

          <article className="guide-card">
            <div className="guide-card-head">
              <h3>Hooks &amp; profiles</h3>
              <span className="tag">fail-open</span>
            </div>
            <p className="muted">
              Generated scripts and Claude snippets live under <code>.smarttoken/clients/hooks/</code>. The installer
              merges with a backup and never overwrites existing user hooks or MCP entries.
            </p>
            <div className="table-wrap">
              <table className="data-table guide-table">
                <caption className="sr-only">Hook profiles and enabled hooks</caption>
                <thead>
                  <tr>
                    <th scope="col">Profile</th>
                    <th scope="col">Enabled hooks</th>
                  </tr>
                </thead>
                <tbody>
                  <tr>
                    <td><code>minimal</code></td>
                    <td>session-start</td>
                  </tr>
                  <tr>
                    <td><code>standard</code></td>
                    <td>session-start, session-end, pre-compact</td>
                  </tr>
                  <tr>
                    <td><code>strict</code></td>
                    <td>all of standard + user-prompt</td>
                  </tr>
                </tbody>
              </table>
            </div>
            <div className="code-block">
              <CopyButton text={HOOK_SNIPPET} label="Copy hook examples" />
              <pre className="code">{HOOK_SNIPPET}</pre>
            </div>
            <p className="guide-footnote muted">
              <code>SMARTTOKEN_DISABLED_HOOKS</code> accepts a comma list or <code>*</code>; <code>--dry-run</code> prints
              the planned action without touching the store; <code>SMARTTOKEN_HOOK_TIMEOUT_MS</code> bounds execution.
            </p>
          </article>

          <article className="guide-card">
            <div className="guide-card-head">
              <h3>CLI, vault &amp; coexistence</h3>
              <span className="tag">local-only</span>
            </div>
            <p className="muted">
              Use CLI commands for scripted workflows, portable bundles and read-only diagnostics. SmartToken keeps its
              own <code>.smarttoken/</code> data and never writes ACS or 9Router databases.
            </p>
            <div className="code-block">
              <CopyButton text={VAULT_CLI_SNIPPET} label="Copy CLI workflow" />
              <pre className="code">{VAULT_CLI_SNIPPET}</pre>
            </div>
            <ul className="guide-list">
              <li><code>vault import</code> verifies every hash, size, path and secret scan before writing.</li>
              <li><code>route evolve</code> recomputes decayed confidence; <code>route prune</code> only archives or marks stale.</li>
              <li><code>smarttoken doctor</code> is read-only: integrity, drift, DB size, prune hints.</li>
              <li>ACS coexistence: <code>smarttoken acs preflight|install|sync|status|verify|uninstall</code>.</li>
            </ul>
          </article>
        </div>
      </section>

      <aside className="guide-rules" aria-label="Safety guardrails">
        <div className="section-title">
          <Icon name="check" size={14} /> Guardrails
        </div>
        <div className="guide-rules-grid">
          <span><strong>Zero-LLM default</strong> deterministic recall, scoring and compaction.</span>
          <span><strong>Evidence gate</strong> verified requires non-empty verify evidence.</span>
          <span><strong>No hard delete</strong> archive, stale and prune are reversible.</span>
          <span><strong>Secrets blocked</strong> scan on write, vault import and telemetry redaction.</span>
          <span><strong>Bounded outputs</strong> suggestions ≤3, hooks bounded, doctor ≤12 lines.</span>
          <span><strong>Local data</strong> project files in <code>.smarttoken/</code>; no ACS data writes.</span>
        </div>
      </aside>

      {confirmAction && (
        <Modal
          title={confirmAction === 'stop' ? 'Stop SmartToken server?' : 'Quit SmartToken?'}
          onClose={() => setConfirmAction(null)}
          width={460}
        >
          <p className="helper">
            {confirmAction === 'stop'
              ? 'The HTTP API, dashboard and HTTP MCP will stop. Local data and drafts stay intact; restart with `smarttoken serve --port 4317`.'
              : 'The server will shut down and the desktop shell (if used) will close. Local data stays intact.'}
          </p>
          <div className="modal-actions">
            <button type="button" onClick={() => setConfirmAction(null)}>
              Cancel
            </button>
            <button
              type="button"
              className={confirmAction === 'stop' ? 'primary' : 'danger-ghost'}
              onClick={() => {
                const action = confirmAction
                setConfirmAction(null)
                runtimeControl(action)
              }}
              disabled={!!controlBusy}
            >
              {confirmAction === 'stop' ? 'Stop server' : 'Quit app'}
            </button>
          </div>
        </Modal>
      )}
    </div>
  )
}

function TokenDialog({ hasToken, onApply, onClose }) {
  const [value, setValue] = useState('')
  const [show, setShow] = useState(false)
  const inputRef = useRef(null)

  const save = (clear = false) => {
    onApply(clear ? '' : value.trim())
    onClose()
  }

  return (
    <Modal title="API bearer token" onClose={onClose} width={460} initialFocusRef={inputRef}>
      <form
        onSubmit={(e) => {
          e.preventDefault()
          save(false)
        }}
      >
        <p className="helper">
          Only needed when the server sets <code>SMARTTOKEN_TOKEN</code>. Stored in this browser&apos;s localStorage only.
        </p>
        <div className="field">
          <label htmlFor="token-input">Bearer token</label>
          <div className="input-row">
            <input
              id="token-input"
              ref={inputRef}
              type={show ? 'text' : 'password'}
              autoComplete="off"
              spellCheck="false"
              value={value}
              placeholder={hasToken ? 'Enter a new token to replace…' : 'Paste token…'}
              aria-describedby="token-help"
              onChange={(e) => setValue(e.target.value)}
            />
            <button type="button" onClick={() => setShow((s) => !s)} aria-pressed={show}>
              {show ? 'Hide' : 'Show'}
            </button>
          </div>
          <span id="token-help" className="helper">
            Status: {hasToken ? 'token stored in this browser' : 'no token stored'}.
          </span>
        </div>
        <div className="modal-actions">
          {hasToken && (
            <button type="button" onClick={() => save(true)} disabled={false}>
              Clear token
            </button>
          )}
          <button type="button" onClick={onClose}>Cancel</button>
          <button type="submit" className="primary">Save token</button>
        </div>
      </form>
    </Modal>
  )
}

export default function App() {
  const [tab, setTab] = useState('board')
  const [status, setStatus] = useState(null)
  const [routes, setRoutes] = useState([])
  const [graph, setGraph] = useState({ nodes: [], edges: [] })
  const [openId, setOpenId] = useState(null)
  const [paths, setPaths] = useState([])
  const [openPathId, setOpenPathId] = useState(null)
  const [showNew, setShowNew] = useState(false)
  const [showToken, setShowToken] = useState(false)
  const [err, setErr] = useState('')
  const [loading, setLoading] = useState(true)
  const [online, setOnline] = useState(false)
  const [hasToken, setHasToken] = useState(!!localStorage.getItem('smarttoken_token'))
  const isDesktop =
    typeof window !== 'undefined' && Boolean(window.__TAURI_INTERNALS__ || window.__TAURI__)

  const refresh = async () => {
    try {
      const [st, rl, gr, pl] = await Promise.all([api('/status'), api('/routes'), api('/graph'), api('/paths')])
      setStatus(st)
      setRoutes(rl.routes)
      setGraph(gr)
      setPaths(pl.paths || [])
      setOnline(true)
      setErr('')
    } catch (e) {
      setOnline(false)
      setErr(e.message)
    } finally {
      setLoading(false)
    }
  }
  useEffect(() => {
    refresh()
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [])
  useEffect(() => {
    const id = window.setInterval(async () => {
      try {
        const st = await api('/status')
        setStatus(st)
        setOnline(true)
      } catch {
        setOnline(false)
      }
    }, 15000)
    return () => window.clearInterval(id)
  }, [])

  const onEvent = async (id, kind, evidence) => {
    await api(`/routes/${id}/events`, { method: 'POST', body: JSON.stringify({ kind, evidence }) })
    await refresh()
  }

  const applyToken = (next) => {
    if (next) localStorage.setItem('smarttoken_token', next)
    else localStorage.removeItem('smarttoken_token')
    setHasToken(!!next)
    refresh()
  }

  const markOffline = () => {
    setOnline(false)
    setStatus(null)
  }
  const paused = Boolean(status?.paused)

  return (
    <div className="app">
      <header className="app-header">
        <div className="brand">
          <img src="/brand/logo.png" alt="" width="36" height="36" className="brand-logo" />
          <div className="brand-text">
            <span className="brand-name">SmartToken</span>
            <span className="brand-sub">Route memory</span>
          </div>
        </div>

        <nav className="tabs" aria-label="Primary">
          {TABS.map((t) => (
            <button
              type="button"
              key={t.id}
              className={`tab${tab === t.id ? ' active' : ''}`}
              aria-current={tab === t.id ? 'page' : undefined}
              onClick={() => setTab(t.id)}
            >
              <Icon name={t.icon} size={15} />
              <span>{t.label}</span>
            </button>
          ))}
        </nav>

        <div className="head-right">
          <span
            className={`runtime-chip ${
              online ? (paused ? 'is-paused' : 'is-online') : 'is-offline'
            }`}
            role="status"
            title={
              online && status
                ? `SmartToken ${status.version} · pid ${status.runtime?.pid ?? '—'} · uptime ${fmtUptime(status.runtime?.uptime_seconds)}${paused ? ' · automation paused' : ''}`
                : 'API server unreachable'
            }
          >
            <span className="runtime-dot" aria-hidden="true" />
            <span className="runtime-label">
              {online ? (paused ? 'API paused' : 'API live') : 'API offline'}
            </span>
          </span>
          {isDesktop && (
            <span className="runtime-chip is-desktop" title="Running inside the desktop shell (Tauri)">
              <Icon name="layers" size={12} />
              <span className="runtime-label">Desktop</span>
            </span>
          )}
          {status?.root && (
            <span className="workspace-chip" title={status.root}>
              <Icon name="folder" size={13} /> <span className="workspace-path">{status.root}</span>
            </span>
          )}
          <button
            type="button"
            className="token-btn"
            onClick={() => setShowToken(true)}
            aria-label={`API bearer token, ${hasToken ? 'configured' : 'not configured'}`}
            title="Set API bearer token"
          >
            <Icon name="key" size={14} />
            <span className="token-label">Token</span>
            <span className={`token-dot${hasToken ? ' on' : ''}`} aria-hidden="true" />
          </button>
          <button
            type="button"
            className="primary"
            onClick={() => setShowNew(true)}
          >
            <Icon name="plus" size={15} /> <span>New route</span>
          </button>
        </div>
      </header>

      {err && (
        <div className="alert error app-alert" role="alert">
          <Icon name="alert" size={15} /> <span className="alert-text">{err}</span>
          <button type="button" className="icon-btn ghost" aria-label="Dismiss error" onClick={() => setErr('')}>
            <Icon name="close" size={14} />
          </button>
        </div>
      )}

      {status && (
        <div className="statusbar" role="status" aria-live="polite">
          <span className="stat-chip"><strong>{status.routes}</strong> routes</span>
          <span className="stat-chip"><strong>{status.paths}</strong> paths</span>
          {COLUMNS.map((c) => (
            <span key={c} className="stat-chip">
              <i style={{ background: COLORS[c] }} aria-hidden="true" />
              {c} <strong>{status.counts[c] ?? 0}</strong>
            </span>
          ))}
        </div>
      )}

      <main aria-busy={loading}>
        {loading ? (
          <div className="loading-state" role="status">
            <span className="spinner" aria-hidden="true" /> Loading route memory…
          </div>
        ) : (
          <>
            {tab === 'board' && (
              <Board routes={routes} onEvent={onEvent} onOpen={setOpenId} onNew={() => setShowNew(true)} />
            )}
            {tab === 'impact' && <ImpactPanel routes={routes} onNew={() => setShowNew(true)} />}
            {tab === 'routes' && (
              <RoutesPanel routes={routes} onOpen={setOpenId} onNew={() => setShowNew(true)} />
            )}
            {tab === 'recall' && <RecallPanel onOpen={setOpenId} />}
            {tab === 'compact' && <CompactPanel onDone={refresh} onOpen={setOpenId} />}
            {tab === 'universe' && (
              <Universe
                graph={graph}
                paths={paths}
                onOpenRoute={(id) => {
                  setOpenPathId(null)
                  setOpenId(id)
                }}
                onOpenPath={setOpenPathId}
              />
            )}
            {tab === 'guides' && (
              <GuidesPanel
                status={status}
                online={online}
                isDesktop={isDesktop}
                onRefresh={refresh}
                onServerStopped={markOffline}
              />
            )}
          </>
        )}
      </main>

      {openId && <RouteDrawer id={openId} onClose={() => setOpenId(null)} onEvent={onEvent} onSaved={refresh} />}
      {openPathId && (
        <PathPanel
          path={paths.find((p) => p.id === openPathId)}
          onClose={() => setOpenPathId(null)}
          onOpenRoute={(rid) => {
            setOpenPathId(null)
            setOpenId(rid)
          }}
        />
      )}
      {showNew && <NewRoute onClose={() => setShowNew(false)} onCreated={refresh} />}
      {showToken && (
        <TokenDialog hasToken={hasToken} onApply={applyToken} onClose={() => setShowToken(false)} />
      )}
    </div>
  )
}
