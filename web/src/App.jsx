import React, { useEffect, useMemo, useRef, useState } from 'react'

const API = '/api/v1'
const COLUMNS = ['draft', 'testing', 'verified', 'stale', 'archived']
const PERSONAS = ['coder', 'debugger', 'reviewer', 'planner', 'architect', 'tester', 'refactorer', 'migrator', 'ops', 'security']
const COLORS = { draft: '#94a3b8', testing: '#fbbf24', verified: '#34d399', stale: '#f87171', archived: '#475569', path: '#a78bfa' }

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

function Pill({ children, color }) {
  return <span className="pill" style={{ borderColor: color, color }}>{children}</span>
}

function Board({ routes, onEvent, onOpen }) {
  const [dragId, setDragId] = useState(null)
  const drop = async (col) => {
    if (!dragId) return
    const r = routes.find((x) => x.id === dragId)
    setDragId(null)
    if (!r || r.status === col) return
    if (col === 'draft') return
    let kind = col === 'verified' ? 'verify' : col === 'testing' ? 'testing' : col === 'stale' ? 'stale' : 'archive'
    let evidence = ''
    if (col === 'verified') {
      evidence = window.prompt('Evidence required to verify (command + result, commit, test output):') || ''
      if (!evidence.trim()) return
    }
    await onEvent(r.id, kind, evidence)
  }
  if (routes.length === 0) {
    return (
      <div className="empty-hero">
        <img src="/brand/empty-board.png" alt="" />
        <h2>No routes yet</h2>
        <p className="muted">Create your first route or run <code>smarttoken init</code> to seed examples.</p>
      </div>
    )
  }
  return (
    <div className="board">
      {COLUMNS.map((col) => {
        const items = routes.filter((r) => r.status === col)
        return (
          <div key={col} className="column" onDragOver={(e) => e.preventDefault()} onDrop={() => drop(col)}>
            <div className="column-head">
              <span style={{ color: COLORS[col] }}>●</span> {col}
              <span className="count">{items.length}</span>
            </div>
            <div className="column-body">
              {items.map((r) => (
                <div key={r.id} className="card" draggable onDragStart={() => setDragId(r.id)} onClick={() => onOpen(r.id)}>
                  <div className="card-title">{r.pinned ? '★ ' : ''}{r.problem_sig}</div>
                  <div className="card-meta">
                    <Pill color={COLORS[col]}>{r.task_type}</Pill>
                    {r.stack.slice(0, 3).map((s) => <span key={s} className="tag">{s}</span>)}
                  </div>
                </div>
              ))}
              {items.length === 0 && <div className="empty">drop here</div>}
            </div>
          </div>
        )
      })}
    </div>
  )
}

function RouteDrawer({ id, onClose, onEvent, onSaved }) {
  const [data, setData] = useState(null)
  const [err, setErr] = useState('')
  const [editing, setEditing] = useState(false)
  const [form, setForm] = useState(null)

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
    } catch (e) {
      setErr(e.message)
    }
  }
  useEffect(() => { load() }, [id])

  const feedback = async (kind, needEvidence) => {
    let evidence = ''
    if (needEvidence) {
      evidence = window.prompt(kind === 'verify' ? 'Evidence (command + result):' : 'What failed? (evidence):') || ''
      if (!evidence.trim()) return
    }
    try {
      await onEvent(id, kind, evidence)
      await load()
      onSaved()
    } catch (e) {
      setErr(e.message)
    }
  }

  const save = async () => {
    try {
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
    }
  }

  if (!data) return <div className="drawer"><button onClick={onClose}>close</button><p>Loading...</p></div>
  const r = data.route
  return (
    <div className="drawer">
      <div className="drawer-head">
        <strong>{r.id}</strong>
        <button onClick={onClose}>close</button>
      </div>
      {err && <div className="error">{err}</div>}
      <div className="row">
        <Pill color={COLORS[r.status]}>{r.status}</Pill>
        <Pill color="#38bdf8">{r.scope}</Pill>
        <span className="muted">ok {data.outcomes.ok} · fail {data.outcomes.fail}</span>
      </div>
      {!editing ? (
        <>
          <h2>{r.problem_sig}</h2>
          <div className="meta-grid">
            <div><label>task_type</label><span>{r.task_type}</span></div>
            <div><label>stack</label><span>{r.stack.join(', ')}</span></div>
            <div><label>persona</label><span>{r.persona.join(', ')}</span></div>
            <div><label>tool_version</label><span>{r.tool_version || '-'}</span></div>
          </div>
          <label>verify_cmd</label>
          <pre className="code">{r.verify_cmd || '-'}</pre>
          <label>body</label>
          <pre className="body">{r.body}</pre>
          <div className="actions">
            <button className="primary" onClick={() => feedback('verify', true)}>Verify + evidence</button>
            <button onClick={() => feedback('fail', true)}>Fail</button>
            <button onClick={() => feedback('testing', false)}>Mark testing</button>
            <button onClick={() => feedback('stale', false)}>Mark stale</button>
            <button onClick={() => feedback('archive', false)}>Archive</button>
            <button onClick={() => feedback('pin', false)}>{r.pinned ? 'Pinned' : 'Pin'}</button>
            <button onClick={() => setEditing(true)}>Edit</button>
          </div>
        </>
      ) : (
        <>
          <label>problem_sig</label>
          <input value={form.problem_sig} onChange={(e) => setForm({ ...form, problem_sig: e.target.value })} />
          <label>task_type</label>
          <input value={form.task_type} onChange={(e) => setForm({ ...form, task_type: e.target.value })} />
          <label>stack (comma)</label>
          <input value={form.stack} onChange={(e) => setForm({ ...form, stack: e.target.value })} />
          <label>persona (comma)</label>
          <input value={form.persona} onChange={(e) => setForm({ ...form, persona: e.target.value })} />
          <label>verify_cmd</label>
          <input value={form.verify_cmd} onChange={(e) => setForm({ ...form, verify_cmd: e.target.value })} />
          <label>body</label>
          <textarea rows={14} value={form.body} onChange={(e) => setForm({ ...form, body: e.target.value })} />
          <div className="actions">
            <button className="primary" onClick={save}>Save</button>
            <button onClick={() => setEditing(false)}>Cancel</button>
          </div>
        </>
      )}
      <label>events</label>
      <div className="events">
        {data.events.map((ev) => (
          <div key={ev.id} className="event">
            <strong>{ev.kind}</strong> <span className="muted">{ev.created_at}</span>
            {ev.evidence && <div>{ev.evidence}</div>}
          </div>
        ))}
        {data.events.length === 0 && <span className="muted">no events yet</span>}
      </div>
    </div>
  )
}

function NewRoute({ onClose, onCreated }) {
  const [f, setF] = useState({ problem_sig: '', task_type: 'bugfix', stack: '', persona: 'coder', verify_cmd: '', body: '' })
  const [err, setErr] = useState('')
  const submit = async () => {
    try {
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
    } catch (e) {
      setErr(e.message)
    }
  }
  return (
    <div className="modal-bg" onClick={onClose}>
      <div className="modal" onClick={(e) => e.stopPropagation()}>
        <h2>New route (draft)</h2>
        {err && <div className="error">{err}</div>}
        <label>problem_sig *</label>
        <input autoFocus value={f.problem_sig} onChange={(e) => setF({ ...f, problem_sig: e.target.value })} />
        <div className="grid2">
          <div><label>task_type</label><input value={f.task_type} onChange={(e) => setF({ ...f, task_type: e.target.value })} /></div>
          <div><label>stack (comma)</label><input value={f.stack} onChange={(e) => setF({ ...f, stack: e.target.value })} /></div>
        </div>
        <div className="grid2">
          <div><label>persona (comma)</label><input value={f.persona} onChange={(e) => setF({ ...f, persona: e.target.value })} /></div>
          <div><label>verify_cmd</label><input value={f.verify_cmd} onChange={(e) => setF({ ...f, verify_cmd: e.target.value })} /></div>
        </div>
        <label>body</label>
        <textarea rows={10} value={f.body} onChange={(e) => setF({ ...f, body: e.target.value })} placeholder="## Gejala&#10;## Langkah&#10;## Verifikasi&#10;## Jebakan&#10;## Bukti" />
        <div className="actions">
          <button className="primary" onClick={submit}>Create draft</button>
          <button onClick={onClose}>Cancel</button>
        </div>
      </div>
    </div>
  )
}

function RecallPanel({ onOpen }) {
  const [q, setQ] = useState('cors preflight express')
  const [persona, setPersona] = useState('')
  const [budget, setBudget] = useState(16000)
  const [res, setRes] = useState(null)
  const [err, setErr] = useState('')
  const run = async () => {
    setErr('')
    try {
      const d = await api('/recall', { method: 'POST', body: JSON.stringify({ query: q, persona: persona || null, budget_tokens: Number(budget) }) })
      setRes(d)
    } catch (e) { setErr(e.message) }
  }
  return (
    <div className="panel">
      <div className="recall-bar">
        <input value={q} onChange={(e) => setQ(e.target.value)} placeholder="Describe task / symptom..." onKeyDown={(e) => e.key === 'Enter' && run()} />
        <select value={persona} onChange={(e) => setPersona(e.target.value)}>
          <option value="">all personas</option>
          {PERSONAS.map((p) => <option key={p}>{p}</option>)}
        </select>
        <input type="number" value={budget} onChange={(e) => setBudget(e.target.value)} title="budget tokens" />
        <button className="primary" onClick={run}>Recall</button>
      </div>
      {err && <div className="error">{err}</div>}
      {res && (
        <>
          <div className="meter">
            <div>tokens used <strong>{res.tokens_used}</strong> / budget {res.budget_tokens}</div>
            <div className="meter-bar"><div style={{ width: `${Math.min(100, (res.tokens_used / res.budget_tokens) * 100)}%` }} /></div>
          </div>
          {res.hits.map((h) => (
            <div key={h.route.id} className="hit" onClick={() => onOpen(h.route.id)}>
              <div className="hit-head">
                <strong>{h.route.problem_sig}</strong>
                <span className="score">{h.score.toFixed(3)}</span>
              </div>
              <div className="card-meta">
                <Pill color={COLORS[h.route.status]}>{h.route.status}</Pill>
                <span className="tag">sim {h.similarity.toFixed(2)}</span>
                <span className="tag">success {h.success_rate.toFixed(2)}</span>
                <span className="tag">{h.tokens} tok</span>
                {h.matched.slice(0, 5).map((m) => <span key={m} className="tag match">{m}</span>)}
              </div>
            </div>
          ))}
          {res.hits.length === 0 && <div className="empty">no hits</div>}
        </>
      )}
    </div>
  )
}

function CompactPanel({ onDone, onOpen }) {
  const [est, setEst] = useState(null)
  const [applied, setApplied] = useState(null)
  const [err, setErr] = useState('')
  const estimate = async () => {
    try { setEst(await api('/compact/estimate')); setApplied(null); setErr('') } catch (e) { setErr(e.message) }
  }
  const apply = async () => {
    if (!window.confirm('Apply deterministic compaction? Archived routes are kept and reversible.')) return
    try { setApplied(await api('/compact/apply', { method: 'POST' })); setEst(await api('/compact/estimate')); onDone() } catch (e) { setErr(e.message) }
  }
  useEffect(() => { estimate() }, [])
  return (
    <div className="panel">
      <div className="recall-bar">
        <button className="primary" onClick={estimate}>Estimate (deterministic, no LLM)</button>
        <button onClick={apply} disabled={!est || (est.clusters.length === 0 && est.stale_ids.length === 0)}>Apply compaction</button>
      </div>
      {err && <div className="error">{err}</div>}
      {est && (
        <>
          <div className="stats">
            <div><strong>{est.verified_routes}</strong><span>verified routes</span></div>
            <div><strong>{est.draft_routes}</strong><span>draft routes</span></div>
            <div><strong>{est.clusters.length}</strong><span>merge clusters</span></div>
            <div><strong>{est.stale_ids.length}</strong><span>stale drafts</span></div>
            <div><strong>{est.estimated_tokens_saved}</strong><span>est. tokens saved</span></div>
          </div>
          <h3>Clusters</h3>
          {est.clusters.map((c) => (
            <div key={c.key} className="hit">
              <strong>{c.task_type}</strong> · {c.stack.join(', ')} · {c.route_ids.length} routes
              <div className="muted">canonical {c.canonical} — {c.reason}</div>
            </div>
          ))}
          {est.clusters.length === 0 && <div className="muted">No verified duplicates to merge.</div>}
          <h3>Stale drafts</h3>
          {est.stale_ids.map((id) => <div key={id} className="muted">{id}</div>)}
          {est.stale_ids.length === 0 && <div className="muted">None.</div>}
        </>
      )}
      {applied && (
        <>
          <h3>Applied</h3>
          <div className="muted">{applied.paths_created.length} paths created, {applied.archived_ids.length + applied.stale_archived_ids.length} routes archived.</div>
          {applied.paths_created.map((p) => (
            <div key={p.id} className="hit" onClick={() => onOpen(p.route_ids[0])}>
              <strong>{p.title}</strong> <span className="tag">{p.id}</span>
            </div>
          ))}
        </>
      )}
    </div>
  )
}


function PathPanel({ path, onClose, onOpenRoute }) {
  if (!path) return null
  return (
    <div className="drawer">
      <div className="drawer-head">
        <strong>{path.id}</strong>
        <button onClick={onClose}>close</button>
      </div>
      <div className="row"><Pill color="#a78bfa">knowledge path</Pill><span className="muted">v{path.version}</span></div>
      <h2>{path.title}</h2>
      <div className="meta-grid">
        <div><label>task_type</label><span>{path.task_type}</span></div>
        <div><label>stack</label><span>{path.stack.join(', ')}</span></div>
      </div>
      <label>routes</label>
      <div className="events">
        {path.route_ids.map((rid) => (
          <div key={rid} className="event" onClick={() => onOpenRoute(rid)} style={{ cursor: 'pointer' }}>
            <strong>{rid}</strong>
          </div>
        ))}
      </div>
      <label>body</label>
      <pre className="body">{path.body}</pre>
    </div>
  )
}

function Universe({ graph, paths, onOpenRoute, onOpenPath }) {
  const W = 1100, H = 640
  const [statusFilter, setStatusFilter] = useState('all')
  const [edgeFilter, setEdgeFilter] = useState('all')
  const [search, setSearch] = useState('')
  const [windowDays, setWindowDays] = useState(0)
  const [focusId, setFocusId] = useState(null)
  const [view, setView] = useState({ scale: 1, tx: 0, ty: 0 })
  const dragRef = useRef(null)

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

  const layout = useMemo(() => {
    const nodes = visible.nodes.map((n, i) => ({
      ...n,
      x: W / 2 + Math.cos((i / Math.max(1, visible.nodes.length)) * Math.PI * 2) * 220 + (i % 3) * 30,
      y: H / 2 + Math.sin((i / Math.max(1, visible.nodes.length)) * Math.PI * 2) * 180 + (i % 5) * 20,
    }))
    const idx = new Map(nodes.map((n, i) => [n.id, i]))
    const edges = visible.edges.filter((e) => idx.has(e.source) && idx.has(e.target)).map((e) => ({ ...e, a: idx.get(e.source), b: idx.get(e.target) }))
    const k = Math.sqrt((W * H) / Math.max(1, nodes.length)) * 0.55
    let temp = 120
    for (let it = 0; it < 220; it++) {
      for (let i = 0; i < nodes.length; i++) {
        let fx = 0, fy = 0
        for (let j = 0; j < nodes.length; j++) {
          if (i === j) continue
          const dx = nodes[i].x - nodes[j].x, dy = nodes[i].y - nodes[j].y
          const d = Math.max(12, Math.hypot(dx, dy))
          fx += (dx / d) * ((k * k) / d)
          fy += (dy / d) * ((k * k) / d)
        }
        for (const e of edges) {
          if (e.a !== i && e.b !== i) continue
          const j = e.a === i ? e.b : e.a
          const dx = nodes[i].x - nodes[j].x, dy = nodes[i].y - nodes[j].y
          const d = Math.max(12, Math.hypot(dx, dy))
          const strength = e.kind === 'derived_from' ? 0.25 : 0.08
          fx -= (dx / d) * d * strength
          fy -= (dy / d) * d * strength
        }
        fx += (W / 2 - nodes[i].x) * 0.015
        fy += (H / 2 - nodes[i].y) * 0.015
        const len = Math.max(1, Math.hypot(fx, fy))
        nodes[i].x = Math.min(W - 40, Math.max(40, nodes[i].x + (fx / len) * Math.min(len, temp)))
        nodes[i].y = Math.min(H - 40, Math.max(40, nodes[i].y + (fy / len) * Math.min(len, temp)))
      }
      temp *= 0.96
    }
    return { nodes, edges }
  }, [visible])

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

  const onWheel = (e) => {
    e.preventDefault()
    const factor = e.deltaY < 0 ? 1.12 : 0.89
    setView((v) => ({ ...v, scale: Math.min(4, Math.max(0.35, v.scale * factor)) }))
  }
  const onMouseDown = (e) => { dragRef.current = { x: e.clientX, y: e.clientY, tx: view.tx, ty: view.ty } }
  const onMouseMove = (e) => {
    if (!dragRef.current) return
    const d = dragRef.current
    setView((v) => ({ ...v, tx: d.tx + (e.clientX - d.x), ty: d.ty + (e.clientY - d.y) }))
  }
  const stopDrag = () => { dragRef.current = null }

  const statuses = ['all', 'draft', 'testing', 'verified', 'stale', 'archived', 'path']
  const edgeKinds = ['all', 'similar_to', 'derived_from', 'merged_into']

  if (!graph.nodes.length) {
    return (
      <div className="empty-hero">
        <img src="/brand/empty-universe.png" alt="" />
        <h2>Your memory universe is empty</h2>
        <p className="muted">Create routes and verify them. Similar routes connect automatically; compaction turns clusters into knowledge paths.</p>
      </div>
    )
  }

  return (
    <div className="universe">
      <div className="universe-bar">
        <input placeholder="search node..." value={search} onChange={(e) => setSearch(e.target.value)} />
        <select value={statusFilter} onChange={(e) => setStatusFilter(e.target.value)}>
          {statuses.map((s) => <option key={s} value={s}>{s === 'all' ? 'all status' : s}</option>)}
        </select>
        <select value={edgeFilter} onChange={(e) => setEdgeFilter(e.target.value)}>
          {edgeKinds.map((k) => <option key={k} value={k}>{k === 'all' ? 'all edges' : k}</option>)}
        </select>
        <label className="slider">window: {windowDays === 0 ? 'all time' : `${windowDays}d`}
          <input type="range" min="0" max="180" value={windowDays} onChange={(e) => setWindowDays(Number(e.target.value))} />
        </label>
        <button onClick={() => { setView({ scale: 1, tx: 0, ty: 0 }); setFocusId(null) }}>reset view</button>
        {focusId && <button onClick={() => setFocusId(null)}>clear focus</button>}
      </div>
      {visible.nodes.length === 0 ? <div className="empty">No nodes match the filters.</div> : (
        <svg viewBox={`0 0 ${W} ${H}`} preserveAspectRatio="xMidYMid meet" onWheel={onWheel} onMouseDown={onMouseDown} onMouseMove={onMouseMove} onMouseUp={stopDrag} onMouseLeave={stopDrag}>
          <g transform={`translate(${view.tx} ${view.ty}) scale(${view.scale})`}>
            {layout.edges.map((e, i) => {
              const a = layout.nodes[e.a], b = layout.nodes[e.b]
              const dim = focusSet && !(focusSet.has(e.a) && focusSet.has(e.b))
              return <line key={i} x1={a.x} y1={a.y} x2={b.x} y2={b.y}
                stroke={e.kind === 'derived_from' ? '#a78bfa' : e.kind === 'merged_into' ? '#f59e0b' : '#334155'}
                strokeWidth={e.kind === 'similar_to' ? 0.6 + e.weight * 2 : 1.4}
                strokeDasharray={e.kind === 'merged_into' ? '4 4' : undefined} opacity={dim ? 0.12 : 0.7} />
            })}
            {layout.nodes.map((n) => {
              const idx = layout.nodes.indexOf(n)
              const dim = focusSet && !focusSet.has(idx)
              return (
                <g key={n.id} className="node" opacity={dim ? 0.18 : 1}
                  onClick={(e) => { e.stopPropagation(); if (n.kind === 'path') onOpenPath(n.id); else onOpenRoute(n.id) }}
                  onDoubleClick={(e) => { e.stopPropagation(); setFocusId(n.id) }}>
                  <title>{n.label} — {n.status} — score {Number(n.score).toFixed(3)}</title>
                  <circle cx={n.x} cy={n.y} r={n.kind === 'path' ? 13 : 7 + Math.min(9, n.uses * 1.5)} fill={COLORS[n.status] || '#64748b'} stroke={n.pinned ? '#fff' : focusId === n.id ? '#38bdf8' : 'transparent'} strokeWidth={2}>
                    {n.status === 'verified' && <animate attributeName="opacity" values="1;0.55;1" dur="3s" repeatCount="indefinite" />}
                  </circle>
                  <text x={n.x + 11} y={n.y + 4} fontSize="10" fill="#cbd5e1">{n.label.slice(0, 34)}</text>
                </g>
              )
            })}
          </g>
        </svg>
      )}
      <div className="legend">
        {Object.entries(COLORS).map(([k, c]) => <span key={k}><i style={{ background: c }} />{k}</span>)}
        <span><i style={{ background: '#334155' }} />similar_to</span>
        <span><i style={{ background: '#a78bfa' }} />derived_from</span>
        <span><i style={{ background: '#f59e0b' }} />merged_into</span>
        <span className="muted">click = detail · double-click = focus 2 hops · wheel = zoom · drag = pan</span>
      </div>
    </div>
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
  const [err, setErr] = useState('')
  const [q, setQ] = useState('')
  const [hasToken, setHasToken] = useState(!!localStorage.getItem('smarttoken_token'))

  const setToken = () => {
    const cur = localStorage.getItem('smarttoken_token') || ''
    const next = window.prompt('API bearer token (empty to clear):', cur)
    if (next === null) return
    if (next.trim()) localStorage.setItem('smarttoken_token', next.trim())
    else localStorage.removeItem('smarttoken_token')
    setHasToken(!!next.trim())
    refresh()
  }

  const refresh = async () => {
    try {
      const [st, rl, gr, pl] = await Promise.all([api('/status'), api('/routes'), api('/graph'), api('/paths')])
      setStatus(st)
      setRoutes(rl.routes)
      setGraph(gr)
      setPaths(pl.paths || [])
      setErr('')
    } catch (e) { setErr(e.message) }
  }
  useEffect(() => { refresh() }, [])

  const onEvent = async (id, kind, evidence) => {
    await api(`/routes/${id}/events`, { method: 'POST', body: JSON.stringify({ kind, evidence }) })
    await refresh()
  }

  const filtered = routes.filter((r) => {
    const s = q.toLowerCase()
    return !s || r.problem_sig.toLowerCase().includes(s) || r.stack.join(' ').toLowerCase().includes(s) || r.task_type.toLowerCase().includes(s)
  })

  return (
    <div className="app">
      <header>
        <div className="brand"><img src="/brand/logo.png" alt="" className="brand-logo" />SmartToken <span>route memory</span></div>
        <nav>
          {['board', 'routes', 'recall', 'compact', 'universe'].map((t) => (
            <button key={t} className={tab === t ? 'active' : ''} onClick={() => setTab(t)}>{t}</button>
          ))}
        </nav>
        <div className="head-right">
          {status && <span className="muted">{status.root}</span>}
          <button onClick={setToken} title="Set API bearer token">{hasToken ? 'token ✓' : 'token'}</button>
          <button className="primary" onClick={() => setShowNew(true)}>+ route</button>
        </div>
      </header>
      {err && <div className="error">{err}</div>}
      {status && (
        <div className="statusbar">
          <span>{status.routes} routes</span>
          <span>{status.paths} paths</span>
          {COLUMNS.map((c) => <span key={c}><i style={{ background: COLORS[c] }} />{c} {status.counts[c] ?? 0}</span>)}
        </div>
      )}
      <main>
        {tab === 'board' && <Board routes={routes} onEvent={onEvent} onOpen={setOpenId} />}
        {tab === 'routes' && (
          <div className="panel">
            <input className="search" placeholder="filter routes..." value={q} onChange={(e) => setQ(e.target.value)} />
            {filtered.map((r) => (
              <div key={r.id} className="hit" onClick={() => setOpenId(r.id)}>
                <div className="hit-head">
                  <strong>{r.pinned ? '★ ' : ''}{r.problem_sig}</strong>
                  <Pill color={COLORS[r.status]}>{r.status}</Pill>
                </div>
                <div className="card-meta">
                  <span className="tag">{r.task_type}</span>
                  {r.stack.map((s) => <span key={s} className="tag">{s}</span>)}
                  {r.persona.map((p) => <span key={p} className="tag match">{p}</span>)}
                </div>
              </div>
            ))}
          </div>
        )}
        {tab === 'recall' && <RecallPanel onOpen={setOpenId} />}
        {tab === 'compact' && <CompactPanel onDone={refresh} onOpen={setOpenId} />}
        {tab === 'universe' && <Universe graph={graph} paths={paths} onOpenRoute={(id) => { setOpenPathId(null); setOpenId(id) }} onOpenPath={setOpenPathId} />}
      </main>
      {openId && <RouteDrawer id={openId} onClose={() => setOpenId(null)} onEvent={onEvent} onSaved={refresh} />}
      {openPathId && <PathPanel path={paths.find((p) => p.id === openPathId)} onClose={() => setOpenPathId(null)} onOpenRoute={(rid) => { setOpenPathId(null); setOpenId(rid) }} />}
      {showNew && <NewRoute onClose={() => setShowNew(false)} onCreated={refresh} />}
    </div>
  )
}
