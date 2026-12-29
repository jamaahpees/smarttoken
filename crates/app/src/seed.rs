use smarttoken_core::{RouteDraft, Store};

pub fn seed_routes(store: &Store) -> Result<usize, Box<dyn std::error::Error>> {
    if !store.list_routes()?.is_empty() {
        return Ok(0);
    }
    let samples: Vec<(RouteDraft, Option<(&str, &str)>)> = vec![
        (
            RouteDraft {
                problem_sig: "CORS preflight gagal di Express untuk request dari frontend lokal".into(),
                task_type: "bugfix".into(),
                stack: vec!["node".into(), "express".into()],
                tool_version: "express@5".into(),
                persona: vec!["coder".into(), "debugger".into()],
                scope: "project".into(),
                source: "seed".into(),
                verify_cmd: "curl -i -X OPTIONS http://localhost:3000/api -H 'Origin: http://localhost:5173' -H 'Access-Control-Request-Method: POST'".into(),
                body: "## Gejala\nBrowser blokir request: No 'Access-Control-Allow-Origin' header.\n\n## Langkah\n1. Pasang middleware `cors()` di app Express.\n2. Set origin frontend yang spesifik, bukan `*` untuk cookie.\n3. Pastikan `app.use(cors(...))` dipasang sebelum route.\n\n## Verifikasi\n`curl -i -X OPTIONS ...` harus balas 204 + header `Access-Control-Allow-Origin`.\n\n## Jebakan\nPreflight OPTIONS harus dijawab middleware, bukan handler route.\n\n## Bukti\n".into(),
            },
            Some(("verify", "curl exit 0, HTTP 204, header access-control-allow-origin: http://localhost:5173")),
        ),
        (
            RouteDraft {
                problem_sig: "SQLite lock database is locked saat dua proses menulis bersamaan".into(),
                task_type: "bugfix".into(),
                stack: vec!["rust".into(), "sqlite".into()],
                tool_version: "rusqlite@0.32".into(),
                persona: vec!["debugger".into(), "coder".into()],
                scope: "project".into(),
                source: "seed".into(),
                verify_cmd: "cargo test -p smarttoken-core store::tests::concurrent_writes".into(),
                body: "## Gejala\nError `database is locked` saat writer kedua mulai.\n\n## Langkah\n1. Aktifkan `PRAGMA journal_mode=WAL`.\n2. Set `busy_timeout` di koneksi.\n3. Serialize semua tulis lewat satu writer (channel/queue).\n\n## Verifikasi\nDua proses tulis paralel selesai tanpa error.\n\n## Jebakan\nWAL tidak menyelesaikan dua writer bersamaan; tetap butuh single writer.\n\n## Bukti\n".into(),
            },
            Some(("verify", "cargo test concurrent_writes passed; PRAGMA journal_mode=WAL confirmed")),
        ),
        (
            RouteDraft {
                problem_sig: "Build React Vite gagal karena env var tidak terbaca di client".into(),
                task_type: "bugfix".into(),
                stack: vec!["react".into(), "vite".into()],
                tool_version: "vite@7".into(),
                persona: vec!["coder".into()],
                scope: "project".into(),
                source: "seed".into(),
                verify_cmd: "npm run build && grep -r VITE_API_URL dist/assets | head".into(),
                body: "## Gejala\n`import.meta.env.API_URL` undefined di browser.\n\n## Langkah\n1. Ganti nama ke `VITE_API_URL`.\n2. Restart dev server.\n3. Panggil `import.meta.env.VITE_API_URL`.\n\n## Verifikasi\nNilai muncul di bundle hasil build.\n\n## Jebakan\nHanya prefix `VITE_` yang diekspos Vite.\n\n## Bukti\n".into(),
            },
            Some(("verify", "npm run build exit 0; dist bundle contains VITE_API_URL value")),
        ),
        (
            RouteDraft {
                problem_sig: "Git merge conflict berulang di file lock setelah update dependency".into(),
                task_type: "ops".into(),
                stack: vec!["git".into(), "npm".into()],
                tool_version: "git@2.55".into(),
                persona: vec!["ops".into(), "coder".into()],
                scope: "project".into(),
                source: "seed".into(),
                verify_cmd: "git status --short && git diff --check".into(),
                body: "## Gejala\n`package-lock.json` konflik di setiap merge.\n\n## Langkah\n1. Terima versi satu sisi, lalu regenerate lock: `npm install --package-lock-only`.\n2. Commit lock hasil regenerasi.\n3. Tambah `.gitattributes` untuk lock? Tidak — regenerasi lebih aman.\n\n## Verifikasi\n`git diff --check` bersih dan `npm ci` sukses.\n\n## Jebakan\nJangan merge lock manual baris per baris.\n\n## Bukti\n".into(),
            },
            Some(("verify", "npm ci exit 0 after lock regeneration; git diff --check clean")),
        ),
        (
            RouteDraft {
                problem_sig: "Cargo build lambat karena rebuild semua crate tiap ganti file".into(),
                task_type: "performance".into(),
                stack: vec!["rust".into(), "cargo".into()],
                tool_version: "cargo@1.98".into(),
                persona: vec!["coder".into(), "ops".into()],
                scope: "project".into(),
                source: "seed".into(),
                verify_cmd: "cargo build --timings".into(),
                body: "## Gejala\nBuild ulang penuh > 2 menit untuk perubahan kecil.\n\n## Langkah\n1. Pisahkan crate core dan app di workspace.\n2. Hindari glob import besar di crate core.\n3. Pakai `cargo check` saat iterasi.\n\n## Verifikasi\n`cargo build --timings` menunjukkan hanya crate berubah yang rebuild.\n\n## Jebakan\nFitur `bundled` SQLite dikompilasi sekali; jangan hapus cache target.\n\n## Bukti\n".into(),
            },
            Some(("testing", "cargo check incremental 6s vs full build 90s")),
        ),
        (
            RouteDraft {
                problem_sig: "MCP stdio server tidak merespons initialize dari client".into(),
                task_type: "integration".into(),
                stack: vec!["mcp".into(), "rust".into()],
                tool_version: "mcp@2024-11-05".into(),
                persona: vec!["coder".into()],
                scope: "project".into(),
                source: "seed".into(),
                verify_cmd: "echo '{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{}}' | smarttoken mcp".into(),
                body: "## Gejala\nClient timeout saat handshake.\n\n## Langkah\n1. Balas setiap request ber-id dengan JSON satu baris.\n2. Jangan balas notification tanpa id.\n3. Flush stdout setiap respons.\n\n## Verifikasi\nPipe initialize mengembalikan `serverInfo` + `capabilities`.\n\n## Jebakan\nLog harus ke stderr, bukan stdout.\n\n## Bukti\n".into(),
            },
            Some(("testing", "manual pipe test returned initialize result")),
        ),
        (
            RouteDraft {
                problem_sig: "Token context recall melebihi budget model 8k".into(),
                task_type: "integration".into(),
                stack: vec!["smarttoken".into(), "mcp".into()],
                tool_version: "smarttoken@0.1".into(),
                persona: vec!["coder".into()],
                scope: "project".into(),
                source: "seed".into(),
                verify_cmd: "smarttoken route find 'context budget' --budget 2000".into(),
                body: "## Gejala\nAgent menerima terlalu banyak rute, context penuh.\n\n## Langkah\n1. Pakai progressive disclosure: index dulu.\n2. Set `budget_tokens` di recall.\n3. Minta detail via `get_route`.\n\n## Verifikasi\n`tokens_used <= budget_tokens`.\n\n## Jebakan\nBudget dihitung per panggilan, bukan per sesi.\n\n## Bukti\n".into(),
            },
            None,
        ),
        (
            RouteDraft {
                problem_sig: "Memory poisoning: rute salah tersimpan tanpa verifikasi".into(),
                task_type: "security".into(),
                stack: vec!["smarttoken".into()],
                tool_version: "smarttoken@0.1".into(),
                persona: vec!["security".into(), "reviewer".into()],
                scope: "project".into(),
                source: "seed".into(),
                verify_cmd: "smarttoken route feedback rt-xxx verify --evidence ''".into(),
                body: "## Gejala\nRute tanpa bukti dipakai agent dan menyesatkan.\n\n## Langkah\n1. Tolak `verified` tanpa evidence.\n2. Draft hanya fallback dengan bobot rendah.\n3. Compact hanya menyentuh rute verified.\n\n## Verifikasi\nEvent verify dengan evidence kosong harus error.\n\n## Jebakan\nJangan percaya output model tanpa bukti.\n\n## Bukti\n".into(),
            },
            None,
        ),
        (
            RouteDraft {
                problem_sig: "Stale route setelah library major version naik".into(),
                task_type: "migration".into(),
                stack: vec!["context7".into(), "smarttoken".into()],
                tool_version: "smarttoken@0.1".into(),
                persona: vec!["migrator".into(), "coder".into()],
                scope: "project".into(),
                source: "context7".into(),
                verify_cmd: "smarttoken route list --status stale".into(),
                body: "## Gejala\nRute memakai API library versi lama.\n\n## Langkah\n1. Simpan `library_id` + `library_version` di rute.\n2. Cek versi library repo; jika beda tandai stale.\n3. Ambil ulang fakta via Context7.\n\n## Verifikasi\nRute lama berstatus `stale`, rute baru punya versi terbaru.\n\n## Jebakan\nJangan hapus rute lama; arsipkan sebagai history.\n\n## Bukti\n".into(),
            },
            None,
        ),
        (
            RouteDraft {
                problem_sig: "Recall tidak menemukan rute karena query bahasa berbeda".into(),
                task_type: "bugfix".into(),
                stack: vec!["smarttoken".into()],
                tool_version: "smarttoken@0.1".into(),
                persona: vec!["coder".into()],
                scope: "project".into(),
                source: "seed".into(),
                verify_cmd: "smarttoken route find 'cors preflight'".into(),
                body: "## Gejala\nQuery Inggris tidak cocok dengan rute berbahasa Indonesia.\n\n## Langkah\n1. Tambah embedding lokal (fastembed) untuk similarity semantik.\n2. Simpan sinonim di `problem_sig`.\n3. Fallback FTS + token overlap.\n\n## Verifikasi\nQuery berbeda bahasa tetap mengembalikan rute relevan di top-3.\n\n## Jebakan\nToken overlap saja tidak cukup untuk sinonim.\n\n## Bukti\n".into(),
            },
            None,
        ),
    ];
    let mut n = 0;
    for (draft, ev) in samples {
        let r = store.add_route(draft)?;
        n += 1;
        if let Some((kind, evidence)) = ev {
            store.record_event(&r.id, kind, None, evidence)?;
        }
    }
    Ok(n)
}
