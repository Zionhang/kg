//! Vault content index.
//!
//! The encrypted package stores plain Markdown files with YAML frontmatter.
//! On first open we scan the relevant roots once and persist a compact JSON
//! index next to the user database so later starts are instant.

use crate::akvault::AkVault;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::Mutex;

// ─── Records ─────────────────────────────────────────────────────────

#[derive(Clone, Serialize, Deserialize, Default)]
pub struct QuestionRecord {
    pub question_id: String,
    pub paper_id: String,
    pub region: String,
    pub year: i64,
    pub exam_type: String,
    pub paper_type: String,
    pub subject: String,
    pub question_type: String,
    pub difficulty: i64,
    pub knowledge_point_ids: Vec<String>,
    pub title: String,
    pub stem: String,
    pub item_model: String,
    pub review_status: String,
    pub content_hash: String,
    pub asset_refs: Vec<String>,
    pub material_ids: Vec<String>,
    pub question_no: Option<i64>,
    pub path: String,
    pub source_file: String,
    pub tags: Vec<String>,
}

#[derive(Clone, Serialize, Deserialize, Default)]
pub struct PaperRecord {
    pub paper_id: String,
    pub title: String,
    pub region: String,
    pub year: i64,
    pub exam_type: String,
    pub paper_type: String,
    pub batch: String,
    pub question_ids: Vec<String>,
    pub material_ids: Vec<String>,
    pub duration_seconds: i64,
    pub review_status: String,
    pub path: String,
}

#[derive(Clone, Serialize, Deserialize, Default)]
pub struct MaterialRecord {
    pub material_id: String,
    pub paper_id: String,
    pub region: String,
    pub year: i64,
    pub title: String,
    pub question_ids: Vec<String>,
    pub asset_refs: Vec<String>,
    pub review_status: String,
    pub path: String,
}

#[derive(Clone, Serialize, Deserialize, Default)]
pub struct KpRecord {
    pub knowledge_point_id: String,
    pub title: String,
    pub subject: String,
    pub subject_code: String,
    pub parent_id: Option<String>,
    pub path: String,
    pub kp_path: String,
    pub level: i64,
    pub body: String,
    pub review_status: String,
    pub tags: Vec<String>,
}

#[derive(Clone, Serialize, Deserialize, Default)]
pub struct CardRecord {
    pub knowledge_card_id: String,
    pub title: String,
    pub summary: String,
    pub content_category_code: String,
    pub subject_code: String,
    pub card_type: String,
    pub knowledge_point_ids: Vec<String>,
    pub ui_subject: String,
    pub ui_level1: String,
    pub ui_level2: String,
    pub ui_level3: String,
    pub source_section_aliases: Vec<String>,
    pub method_tags: Vec<String>,
    pub regional_tags: Vec<String>,
    pub evidence_question_ids: Vec<String>,
    pub support_question_ids: Vec<String>,
    pub boundary_question_ids: Vec<String>,
    pub counterexample_question_ids: Vec<String>,
    pub independent_support_count: i64,
    pub observed_region_codes: Vec<String>,
    pub observed_years: Vec<i64>,
    pub evidence_grade: String,
    pub claim_authority: String,
    pub review_status: String,
    pub distribution_status: String,
    pub body: String,
    pub path: String,
    #[serde(default)]
    pub learning_guide_version: i64,
    /// knowledge_family_overview 等总览卡不进可训练思路列表。
    #[serde(default)]
    pub knowledge_card_role: String,
}

#[derive(Clone, Serialize, Deserialize, Default)]
pub struct VaultMeta {
    pub vault_id: String,
    pub name: String,
    pub content_version: String,
    pub schema_version: i64,
    pub question_count: i64,
    pub paper_count: i64,
    pub material_count: i64,
    pub knowledge_point_count: i64,
    pub knowledge_card_count: i64,
    pub regions: Vec<String>,
    pub years: Vec<i64>,
    pub subjects: Vec<String>,
    pub question_types: Vec<String>,
    pub difficulties: Vec<i64>,
    pub authoring_mode: bool,
    pub storage_mode: String,
    pub last_indexed_at: String,
    pub package_size: u64,
    pub root_path: String,
}

#[derive(Clone, Serialize, Deserialize, Default)]
pub struct VaultIndex {
    pub content_version: String,
    pub built_at: String,
    pub questions: Vec<QuestionRecord>,
    pub papers: Vec<PaperRecord>,
    pub materials: Vec<MaterialRecord>,
    pub knowledge_points: Vec<KpRecord>,
    pub knowledge_cards: Vec<CardRecord>,
    #[serde(skip)]
    pub qmap: HashMap<String, usize>,
    #[serde(skip)]
    pub pmap: HashMap<String, usize>,
    #[serde(skip)]
    pub mmap: HashMap<String, usize>,
    #[serde(skip)]
    pub kpmap: HashMap<String, usize>,
    #[serde(skip)]
    pub cardmap: HashMap<String, usize>,
}

impl VaultIndex {
    pub fn rebuild_maps(&mut self) {
        self.qmap = self
            .questions
            .iter()
            .enumerate()
            .map(|(i, q)| (q.question_id.clone(), i))
            .collect();
        self.pmap = self
            .papers
            .iter()
            .enumerate()
            .map(|(i, p)| (p.paper_id.clone(), i))
            .collect();
        self.mmap = self
            .materials
            .iter()
            .enumerate()
            .map(|(i, m)| (m.material_id.clone(), i))
            .collect();
        self.kpmap = self
            .knowledge_points
            .iter()
            .enumerate()
            .map(|(i, k)| (k.knowledge_point_id.clone(), i))
            .collect();
        self.cardmap = self
            .knowledge_cards
            .iter()
            .enumerate()
            .map(|(i, c)| (c.knowledge_card_id.clone(), i))
            .collect();
    }

    pub fn question(&self, id: &str) -> Option<&QuestionRecord> {
        self.qmap.get(id).map(|i| &self.questions[*i])
    }
    pub fn paper(&self, id: &str) -> Option<&PaperRecord> {
        self.pmap.get(id).map(|i| &self.papers[*i])
    }
    pub fn material(&self, id: &str) -> Option<&MaterialRecord> {
        self.mmap.get(id).map(|i| &self.materials[*i])
    }
    pub fn kp(&self, id: &str) -> Option<&KpRecord> {
        self.kpmap.get(id).map(|i| &self.knowledge_points[*i])
    }
    pub fn card(&self, id: &str) -> Option<&CardRecord> {
        self.cardmap
            .get(id)
            .map(|i| &self.knowledge_cards[*i])
    }
}

// ─── Runtime state ───────────────────────────────────────────────────

pub struct VaultInner {
    pub vault: Option<Arc<AkVault>>,
    pub meta: Option<VaultMeta>,
    pub index: Option<Arc<VaultIndex>>,
    pub health: String,
    pub message: String,
    pub progress: u32,
    pub processed: u64,
    pub total: u64,
    pub root_path: Option<String>,
    pub error: Option<String>,
}

pub struct VaultState {
    pub data_dir: PathBuf,
    pub inner: Mutex<VaultInner>,
}

impl VaultState {
    pub fn new(data_dir: PathBuf) -> Arc<Self> {
        Arc::new(Self {
            data_dir,
            inner: Mutex::new(VaultInner {
                vault: None,
                meta: None,
                index: None,
                health: "disconnected".into(),
                message: "尚未连接真题库".into(),
                progress: 0,
                processed: 0,
                total: 0,
                root_path: None,
                error: None,
            }),
        })
    }

    pub fn snapshot(&self) -> Value {
        let g = self.inner.lock().unwrap();
        startup_json(&g)
    }

    pub fn meta_value(&self) -> Option<Value> {
        let g = self.inner.lock().unwrap();
        g.meta.as_ref().map(|m| meta_json(m, g.root_path.as_deref()))
    }

    /// 门禁失败（授权无效、云端密钥与题库包不匹配等）时把健康态置为 error，
    /// 让前端展示「题库连接失败」，而不是停留在未连接状态让题目页整页崩溃。
    pub fn mark_error(&self, message: &str, error: &str) {
        let mut g = self.inner.lock().unwrap();
        if matches!(g.health.as_str(), "ready" | "indexing" | "warning") {
            return;
        }
        g.health = "error".into();
        g.message = message.to_string();
        g.error = Some(error.to_string());
    }

    pub fn index(&self) -> Option<Arc<VaultIndex>> {
        self.inner.lock().unwrap().index.clone()
    }

    pub fn vault(&self) -> Option<Arc<AkVault>> {
        self.inner.lock().unwrap().vault.clone()
    }

    pub fn pattern_db(&self) -> PathBuf {
        self.data_dir.join("vault-cache").join("pattern-center.sqlite")
    }
}

/// Open (and index) synchronously. Used by explicit user actions such as
/// opening a chosen package; startup uses `begin_open`.
pub fn open_sync(state: Arc<VaultState>, path: &Path) -> Result<(), String> {
    {
        let mut g = state.inner.lock().unwrap();
        g.health = "indexing".into();
        g.message = "正在连接真题库…".into();
        g.progress = 0;
        g.processed = 0;
        g.total = 0;
        g.error = None;
        g.root_path = Some(path.display().to_string());
    }
    open_and_index(state, path)
}

/// Force a full re-index by dropping the persisted cache for the current vault.
pub fn rebuild(state: Arc<VaultState>) -> Result<(), String> {
    let path = {
        let g = state.inner.lock().unwrap();
        g.root_path
            .clone()
            .map(PathBuf::from)
            .ok_or_else(|| "尚未连接真题库".to_string())?
    };
    if let Ok(rd) = std::fs::read_dir(state.data_dir.join("vault-cache")) {
        for e in rd.flatten() {
            let p = e.path();
            if p.extension().and_then(|s| s.to_str()) == Some("json") {
                let _ = std::fs::remove_file(p);
            }
        }
    }
    open_sync(state, &path)
}

pub fn startup_json(g: &VaultInner) -> Value {
    json!({
        "health": g.health,
        "message": g.message,
        "progressPercent": g.progress,
        "processedFiles": g.processed,
        "totalFiles": g.total,
        "vaultPath": g.root_path,
        "error": g.error,
    })
}

pub fn meta_json(m: &VaultMeta, root: Option<&str>) -> Value {
    json!({
        "vaultId": m.vault_id,
        "name": m.name,
        "contentVersion": m.content_version,
        "schemaVersion": m.schema_version,
        "rootPath": root.unwrap_or(&m.root_path),
        "questionCount": m.question_count,
        "approvedQuestionCount": m.question_count,
        "paperCount": m.paper_count,
        "materialCount": m.material_count,
        "knowledgePointCount": m.knowledge_point_count,
        "knowledgeCardCount": m.knowledge_card_count,
        "regions": m.regions,
        "years": m.years,
        "subjects": m.subjects,
        "questionTypes": m.question_types,
        "difficulties": m.difficulties,
        "authoringMode": m.authoring_mode,
        "storageMode": "encrypted_package",
        "health": "ready",
        "lastIndexedAt": m.last_indexed_at,
    })
}

// ─── Open / index orchestration ─────────────────────────────────────

/// Resolve a user supplied path (directory or .akvault file) to the package file.
pub fn find_package(path: &Path) -> Result<PathBuf, String> {
    if path.is_file() {
        return Ok(path.to_path_buf());
    }
    if !path.exists() {
        return Err(format!("路径不存在: {}", path.display()));
    }
    if path.is_dir() {
        let mut best: Option<(std::time::SystemTime, PathBuf)> = None;
        if let Ok(rd) = std::fs::read_dir(path) {
            for e in rd.flatten() {
                let p = e.path();
                if p.extension().and_then(|s| s.to_str()) == Some("akvault") {
                    let mt = e
                        .metadata()
                        .and_then(|m| m.modified())
                        .unwrap_or(std::time::SystemTime::UNIX_EPOCH);
                    if best.as_ref().map(|(t, _)| mt > *t).unwrap_or(true) {
                        best = Some((mt, p));
                    }
                }
            }
        }
        if let Some((_, p)) = best {
            return Ok(p);
        }
        return Err(format!(
            "目录中没有找到 .akvault 题库: {}",
            path.display()
        ));
    }
    Err(format!("不支持的路径: {}", path.display()))
}

/// Start opening the vault on a background thread. Returns immediately with
/// the current startup status (`indexing`).
pub fn begin_open(state: Arc<VaultState>, path: PathBuf) -> Value {
    {
        let mut g = state.inner.lock().unwrap();
        g.health = "indexing".into();
        g.message = "正在连接真题库…".into();
        g.progress = 0;
        g.processed = 0;
        g.total = 0;
        g.error = None;
        g.root_path = Some(path.display().to_string());
    }
    let st = state.clone();
    std::thread::spawn(move || {
        log::info!("开始打开题库：{}", path.display());
        match open_and_index(st.clone(), &path) {
            Ok(()) => {
                let g = st.inner.lock().unwrap();
                log::info!(
                    "题库已就绪：{} 道题目",
                    g.index.as_ref().map(|i| i.questions.len()).unwrap_or(0)
                );
            }
            Err(e) => {
                log::warn!("打开题库失败：{e}");
                let mut g = st.inner.lock().unwrap();
                g.health = "error".into();
                g.message = "真题库连接失败".into();
                g.error = Some(e);
            }
        }
    });
    state.snapshot()
}

fn open_and_index(st: Arc<VaultState>, path: &Path) -> Result<(), String> {
    let pkg = find_package(path)?;
    let vault = AkVault::open(&pkg)?;
    let file_size = std::fs::metadata(&pkg).map(|m| m.len()).unwrap_or(0);
    let manifest_text = vault.read_text("vault-manifest.json")?;
    let manifest: Value = serde_json::from_str(&manifest_text)
        .map_err(|e| format!("读取题库清单失败: {e}"))?;
    let meta = meta_from_manifest(&manifest, &pkg, file_size);

    {
        let mut g = st.inner.lock().unwrap();
        g.vault = Some(Arc::new(vault));
        g.meta = Some(meta.clone());
        g.root_path = Some(pkg.display().to_string());
        g.message = "正在建立题库索引…".into();
    }

    // Try the persisted index cache first.
    let cache_path = cache_file(&st.data_dir, &meta);
    if let Ok(raw) = std::fs::read(&cache_path) {
        if let Ok(mut idx) = serde_json::from_slice::<VaultIndex>(&raw) {
            if idx.content_version == meta.content_version {
                idx.rebuild_maps();
                let mut m = meta.clone();
                m.regions = collect_regions(&idx);
                m.subjects = collect_subjects(&idx);
                m.question_types = collect_question_types(&idx);
                m.difficulties = collect_difficulties(&idx);
                m.years = collect_years(&idx);
                let mut g = st.inner.lock().unwrap();
                g.index = Some(Arc::new(idx));
                g.meta = Some(m);
                g.health = "ready".into();
                g.message = "真题库已就绪".into();
                g.progress = 100;
                g.processed = g.total;
                return Ok(());
            }
        }
    }

    let v = st.inner.lock().unwrap().vault.clone().unwrap();
    let mut idx = build_index(&v, &meta, |done, total| {
        let mut g = st.inner.lock().unwrap();
        g.processed = done;
        g.total = total;
        g.progress = if total == 0 {
            0
        } else {
            ((done as f64 / total as f64) * 100.0) as u32
        };
    })?;
    idx.rebuild_maps();

    let mut m = meta.clone();
    m.regions = collect_regions(&idx);
    m.subjects = collect_subjects(&idx);
    m.question_types = collect_question_types(&idx);
    m.difficulties = collect_difficulties(&idx);
    m.years = collect_years(&idx);
    m.last_indexed_at = chrono::Utc::now().to_rfc3339();

    // Persist cache (best effort).
    if let Ok(bytes) = serde_json::to_vec(&idx) {
        let _ = std::fs::create_dir_all(cache_path.parent().unwrap_or(&st.data_dir));
        let tmp = cache_path.with_extension("json.tmp");
        if std::fs::write(&tmp, &bytes).is_ok() {
            let _ = std::fs::rename(&tmp, &cache_path);
        }
    }

    // Extract pattern center database once.
    let pattern_db = st.data_dir.join("vault-cache").join("pattern-center.sqlite");
    if !pattern_db.exists() {
        let _ = v.extract_to("08-索引/规律中心/pattern-center.sqlite", &pattern_db);
    }

    let mut g = st.inner.lock().unwrap();
    g.index = Some(Arc::new(idx));
    g.meta = Some(m);
    g.health = "ready".into();
    g.message = "真题库已就绪".into();
    g.progress = 100;
    g.processed = g.total;
    Ok(())
}

/// 索引格式版本：索引构建逻辑发生影响结果的修复时递增，
/// 使旧缓存文件名失配，触发全量重建。
const INDEX_FORMAT_VERSION: u8 = 7;

fn cache_file(data_dir: &Path, meta: &VaultMeta) -> PathBuf {
    let safe_version: String = meta
        .content_version
        .chars()
        .map(|c| if c.is_alphanumeric() || c == '.' || c == '-' { c } else { '_' })
        .collect();
    data_dir.join("vault-cache").join(format!(
        "{}-{}-{}-i{}.json",
        meta.vault_id,
        safe_version,
        meta.package_size,
        INDEX_FORMAT_VERSION
    ))
}

fn meta_from_manifest(m: &Value, pkg: &Path, package_size: u64) -> VaultMeta {
    let s = |k: &str| m.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
    let n = |k: &str| m.get(k).and_then(|v| v.as_i64()).unwrap_or(0);
    VaultMeta {
        vault_id: s("vault_id"),
        name: s("name"),
        content_version: s("content_version"),
        schema_version: n("schema_version"),
        question_count: n("question_count"),
        paper_count: n("paper_count"),
        material_count: n("material_count"),
        knowledge_point_count: n("knowledge_point_count"),
        knowledge_card_count: n("knowledge_card_count"),
        regions: vec![],
        years: vec![],
        subjects: vec![],
        question_types: vec![],
        difficulties: vec![],
        authoring_mode: false,
        storage_mode: "encrypted_package".into(),
        last_indexed_at: chrono::Utc::now().to_rfc3339(),
        package_size,
        root_path: pkg.display().to_string(),
    }
}

fn collect_regions(idx: &VaultIndex) -> Vec<String> {
    let mut v: Vec<String> = idx
        .papers
        .iter()
        .map(|p| p.region.clone())
        .filter(|r| !r.is_empty())
        .collect();
    v.sort();
    v.dedup();
    v
}
fn collect_subjects(idx: &VaultIndex) -> Vec<String> {
    let mut v: Vec<String> = idx
        .questions
        .iter()
        .map(|q| q.subject.clone())
        .filter(|r| !r.is_empty())
        .collect();
    v.sort();
    v.dedup();
    v
}
fn collect_question_types(idx: &VaultIndex) -> Vec<String> {
    let mut v: Vec<String> = idx
        .questions
        .iter()
        .map(|q| q.question_type.clone())
        .filter(|r| !r.is_empty())
        .collect();
    v.sort();
    v.dedup();
    v
}
fn collect_difficulties(idx: &VaultIndex) -> Vec<i64> {
    let mut v: Vec<i64> = idx.questions.iter().map(|q| q.difficulty).collect();
    v.sort();
    v.dedup();
    v
}
fn collect_years(idx: &VaultIndex) -> Vec<i64> {
    let mut v: Vec<i64> = idx
        .papers
        .iter()
        .map(|p| p.year)
        .filter(|y| *y > 0)
        .collect();
    v.sort();
    v.dedup();
    v
}

// ─── Index building ─────────────────────────────────────────────────

fn build_index(
    v: &AkVault,
    meta: &VaultMeta,
    mut progress: impl FnMut(u64, u64),
) -> Result<VaultIndex, String> {
    let roots: [(&str, u8); 5] = [
        ("02-地区/", 1),          // question
        ("05-试卷/", 2),          // paper
        ("04-材料/", 3),          // material
        ("03-知识点/", 4),        // knowledge point
        ("07-专题/命题规律/", 5), // knowledge card
    ];
    let mut jobs: Vec<(u64, u8, &str)> = Vec::new();
    for (name, e) in v.entries().iter() {
        if !name.ends_with(".md") {
            continue;
        }
        for (prefix, kind) in roots.iter() {
            if name.starts_with(prefix) {
                jobs.push((e.local_offset, *kind, name.as_str()));
                break;
            }
        }
    }
    jobs.sort_by_key(|(off, _, _)| *off);
    let total = jobs.len() as u64;

    let mut questions: Vec<QuestionRecord> = Vec::with_capacity(60_000);
    let mut papers: Vec<PaperRecord> = Vec::with_capacity(1_200);
    let mut materials: Vec<MaterialRecord> = Vec::with_capacity(6_000);
    let mut kps: Vec<KpRecord> = Vec::with_capacity(300);
    let mut cards: Vec<CardRecord> = Vec::with_capacity(1_200);

    let mut done = 0u64;
    let mut last_report = 0u64;
    for (_, kind, name) in jobs.iter() {
        done += 1;
        match *kind {
            1 => {
                // 头部预读只是优化：frontmatter 超过预读上限时解析会失败，
                // 此时必须回退到完整文本再解析一次，否则条目会被静默丢弃。
                if let Ok(head) = v.read_text_head(name, 20_000) {
                    if let Some(q) = parse_question(name, &head, meta) {
                        questions.push(q);
                    } else if let Ok(text) = v.read_text(name) {
                        if let Some(q) = parse_question(name, &text, meta) {
                            questions.push(q);
                        }
                    }
                } else if let Ok(text) = v.read_text(name) {
                    if let Some(q) = parse_question(name, &text, meta) {
                        questions.push(q);
                    }
                }
            }
            2 => {
                if let Ok(head) = v.read_text_head(name, 40_000) {
                    if let Some(p) = parse_paper(name, &head) {
                        papers.push(p);
                    } else if let Ok(text) = v.read_text(name) {
                        if let Some(p) = parse_paper(name, &text) {
                            papers.push(p);
                        }
                    }
                } else if let Ok(text) = v.read_text(name) {
                    if let Some(p) = parse_paper(name, &text) {
                        papers.push(p);
                    }
                }
            }
            3 => {
                if let Ok(head) = v.read_text_head(name, 24_000) {
                    if let Some(m) = parse_material(name, &head) {
                        materials.push(m);
                    } else if let Ok(text) = v.read_text(name) {
                        if let Some(m) = parse_material(name, &text) {
                            materials.push(m);
                        }
                    }
                } else if let Ok(text) = v.read_text(name) {
                    if let Some(m) = parse_material(name, &text) {
                        materials.push(m);
                    }
                }
            }
            4 => {
                if let Ok(text) = v.read_text(name) {
                    if let Some(k) = parse_kp(name, &text) {
                        kps.push(k);
                    }
                }
            }
            5 => {
                if let Ok(head) = v.read_text_head(name, 48_000) {
                    if let Some(c) = parse_card(name, &head) {
                        cards.push(c);
                    } else if let Ok(text) = v.read_text(name) {
                        if let Some(c) = parse_card(name, &text) {
                            cards.push(c);
                        }
                    }
                } else if let Ok(text) = v.read_text(name) {
                    if let Some(c) = parse_card(name, &text) {
                        cards.push(c);
                    }
                }
            }
            _ => {}
        }
        if done - last_report >= 300 {
            last_report = done;
            progress(done, total);
        }
    }
    progress(total, total);

    // Map question knowledge_points ("判断推理/图形推理") to knowledge point ids.
    let mut kp_by_path: HashMap<String, String> = HashMap::new();
    for k in &kps {
        if !k.kp_path.is_empty() {
            kp_by_path.insert(k.kp_path.clone(), k.knowledge_point_id.clone());
        }
        kp_by_path
            .entry(k.title.clone())
            .or_insert_with(|| k.knowledge_point_id.clone());
    }
    for q in &mut questions {
        for kp in q.knowledge_point_ids.iter_mut() {
            if let Some(id) = kp_by_path.get(kp.as_str()) {
                *kp = id.clone();
            }
        }
    }

    normalize_papers(&mut papers, &questions);

    let mut idx = VaultIndex {
        content_version: meta.content_version.clone(),
        built_at: chrono::Utc::now().to_rfc3339(),
        questions,
        papers,
        materials,
        knowledge_points: kps,
        knowledge_cards: cards,
        ..Default::default()
    };
    idx.rebuild_maps();
    Ok(idx)
}

/// 上游数据里有把申论卷标成「行测」的情况（title 与 paper_type 都写错，但 paper_id
/// 和卷内题目都是申论），结果模拟考试列表出现重名卷，选「行测（副省级）」打开的
/// 却是申论题。这里以卷内题目的实际学科为准纠偏：题目类型占多数且与声明不一致时，
/// 同步修正 paper_type、标题里的学科字样和考试时长。
fn normalize_papers(papers: &mut [PaperRecord], questions: &[QuestionRecord]) {
    use std::collections::HashMap;
    // paper_id → (行测题数, 申论题数)
    let mut counts: HashMap<&str, (usize, usize)> = HashMap::new();
    for q in questions {
        if q.paper_id.is_empty() {
            continue;
        }
        let e = counts.entry(q.paper_id.as_str()).or_insert((0, 0));
        if q.paper_type.contains("行测") {
            e.0 += 1;
        } else if q.paper_type.contains("申论") {
            e.1 += 1;
        }
    }
    for p in papers.iter_mut() {
        let Some(&(xc, sl)) = counts.get(p.paper_id.as_str()) else {
            continue;
        };
        if xc == 0 && sl == 0 {
            continue;
        }
        let actual = if sl > xc { "申论" } else { "行测" };
        if p.paper_type.contains(actual) {
            continue;
        }
        let wrong = if actual == "申论" { "行测" } else { "申论" };
        if p.title.contains(wrong) {
            p.title = p.title.replace(wrong, actual);
        }
        p.paper_type = actual.to_string();
        p.duration_seconds = if actual == "申论" { 9000 } else { 7200 };
        log::warn!(
            "试卷 {} 学科声明与卷内题目不符，已按题目纠正为 {}",
            p.paper_id,
            actual
        );
    }
}

// ─── Markdown parsing helpers ───────────────────────────────────────
#[derive(Default)]
struct Frontmatter {
    values: HashMap<String, String>,
    lists: HashMap<String, Vec<String>>,
}

impl Frontmatter {
    fn raw(&self, key: &str) -> Option<&String> {
        self.values.get(key)
    }
    fn string(&self, key: &str) -> String {
        self.values.get(key).cloned().unwrap_or_default()
    }
    fn list(&self, key: &str) -> Vec<String> {
        if let Some(v) = self.lists.get(key) {
            return v.clone();
        }
        if let Some(v) = self.values.get(key) {
            if v.starts_with('[') && v.ends_with(']') {
                return v[1..v.len() - 1]
                    .split(',')
                    .map(|s| s.trim().trim_matches('"').trim_matches('\'').to_string())
                    .filter(|s| !s.is_empty())
                    .collect();
            }
        }
        Vec::new()
    }
    fn i64(&self, key: &str) -> i64 {
        self.values
            .get(key)
            .and_then(|v| v.trim().parse::<i64>().ok())
            .unwrap_or(0)
    }
    fn opt_i64(&self, key: &str) -> Option<i64> {
        self.values.get(key).and_then(|v| v.trim().parse::<i64>().ok())
    }
}

fn split_frontmatter(text: &str) -> (Option<&str>, &str) {
    let t = text.strip_prefix('\u{feff}').unwrap_or(text);
    let t = t.trim_start_matches(['\r', '\n']);
    if !t.starts_with("---") {
        return (None, t);
    }
    let after_first = &t[3..];
    // Find the closing delimiter line.
    let mut pos = 0usize;
    let bytes = after_first.as_bytes();
    while pos < bytes.len() {
        let line_end = after_first[pos..]
            .find('\n')
            .map(|i| pos + i)
            .unwrap_or(bytes.len());
        let line = &after_first[pos..line_end];
        if line.trim_end_matches('\r').trim() == "---" {
            let fm = &after_first[..pos];
            let body = if line_end < bytes.len() {
                &after_first[line_end + 1..]
            } else {
                ""
            };
            return (Some(fm), body);
        }
        pos = line_end + 1;
    }
    (None, t)
}

fn parse_frontmatter(fm: &str) -> Frontmatter {
    let mut out = Frontmatter::default();
    let mut list_key: Option<String> = None;
    for raw_line in fm.lines() {
        let line = raw_line.trim_end_matches('\r');
        if line.trim().is_empty() || line.trim_start().starts_with('#') {
            continue;
        }
        let indented = line.starts_with(' ') || line.starts_with('\t');
        let trimmed = line.trim();
        if indented {
            // 缩进列表：`asset_refs:` / `question_ids:` 后面常写成
            // “  - 值”，旧实现把整行跳过，导致材料图的 asset_refs 全丢。
            if let Some(item) = trimmed.strip_prefix("- ") {
                if let Some(k) = &list_key {
                    out.lists
                        .entry(k.clone())
                        .or_default()
                        .push(unquote(item.trim()));
                }
            } else if trimmed.contains(':') {
                // 进入嵌套映射，后续缩进项不再属于上一个顶层键。
                list_key = None;
            }
            continue;
        }
        if let Some(item) = trimmed.strip_prefix("- ") {
            if let Some(k) = &list_key {
                out.lists
                    .entry(k.clone())
                    .or_default()
                    .push(unquote(item.trim()));
            }
            continue;
        }
        if trimmed == "-" {
            continue;
        }
        if let Some(colon) = trimmed.find(':') {
            let key = trimmed[..colon].trim().to_string();
            let value = trimmed[colon + 1..].trim().to_string();
            if value.is_empty() {
                list_key = Some(key.clone());
                out.values.insert(key.clone(), String::new());
                out.lists.entry(key).or_default();
            } else {
                list_key = None;
                if value.starts_with('[') && value.ends_with(']') {
                    let inner = &value[1..value.len() - 1];
                    let items: Vec<String> = inner
                        .split(',')
                        .map(|s| unquote(s.trim()))
                        .filter(|s| !s.is_empty())
                        .collect();
                    out.lists.insert(key.clone(), items);
                    out.values.insert(key, value);
                } else {
                    out.values.insert(key, unquote(&value));
                }
            }
        }
    }
    out
}

fn unquote(s: &str) -> String {
    let s = s.trim();
    if s.len() >= 2 {
        let b = s.as_bytes();
        if (b[0] == b'"' && b[s.len() - 1] == b'"')
            || (b[0] == b'\'' && b[s.len() - 1] == b'\'')
        {
            return s[1..s.len() - 1].to_string();
        }
    }
    s.to_string()
}

fn first_heading(body: &str) -> Option<String> {
    for line in body.lines() {
        let l = line.trim();
        if let Some(rest) = l.strip_prefix("# ") {
            if !rest.trim().is_empty() {
                return Some(rest.trim().to_string());
            }
        }
    }
    None
}

fn section<'a>(body: &'a str, name: &str, alt: &str) -> Option<&'a str> {
    let mut start = None;
    let mut offset = 0usize;
    for line in body.split_inclusive('\n') {
        let l = line.trim_end_matches(['\r', '\n']);
        if let Some(rest) = l.strip_prefix("## ") {
            let heading = rest.trim();
            if start.is_some() {
                return Some(&body[start.unwrap()..offset]);
            }
            if heading == name || (!alt.is_empty() && heading == alt) {
                start = Some(offset + line.len());
            }
        }
        offset += line.len();
    }
    start.map(|s| &body[s..])
}

fn clean_text(s: &str) -> String {
    let mut out = String::new();
    for line in s.lines() {
        let l = line.trim();
        if l.is_empty() || l.starts_with("![[") || l.starts_with("![") {
            continue;
        }
        if l.starts_with("<!--") {
            continue;
        }
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(l);
    }
    out
}

/// 与 clean_text 相同，但保留题目附件的图片嵌入（![[...]] / ![...]），
/// 前端会把它们渲染成图片。
fn clean_text_keep_images(s: &str) -> String {
    let mut out = String::new();
    for line in s.lines() {
        let l = line.trim();
        if l.is_empty() || l.starts_with("<!--") {
            continue;
        }
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(l);
    }
    pad_table_blocks(&out)
}

/// GFM 表格不能打断段落，表格前必须有空行；而清洗过程会删掉所有空行，
/// 结果材料里的表格被当成普通文字，数字挤成一堆。这里在表格前后补空行。
fn pad_table_blocks(text: &str) -> String {
    fn is_row(l: &str) -> bool {
        l.trim_start().starts_with('|')
    }
    fn is_delim(l: &str) -> bool {
        let t = l.trim();
        t.starts_with('|')
            && t.contains('-')
            && t.chars()
                .all(|c| matches!(c, '|' | '-' | ':' | ' ' | '\t'))
    }
    let lines: Vec<&str> = text.lines().collect();
    let mut out: Vec<&str> = Vec::with_capacity(lines.len() + 8);
    for (i, line) in lines.iter().enumerate() {
        let starts_table =
            is_row(line) && i + 1 < lines.len() && is_delim(lines[i + 1]);
        if starts_table {
            if let Some(prev) = out.last() {
                if !prev.trim().is_empty() {
                    out.push("");
                }
            }
        }
        out.push(*line);
        let ends_table = is_row(line) && (i + 1 >= lines.len() || !is_row(lines[i + 1]));
        if ends_table {
            out.push("");
        }
    }
    out.join("\n").trim().to_string()
}

fn parse_question(path: &str, text: &str, meta: &VaultMeta) -> Option<QuestionRecord> {
    let (fm_text, body) = split_frontmatter(text);
    let fm = parse_frontmatter(fm_text?);
    let qid = fm.string("question_id");
    if qid.is_empty() {
        return None;
    }
    let item_model = {
        let raw = fm.string("item_model");
        if raw.is_empty() {
            let paper_type = fm.string("paper_type");
            let subject = fm.string("subject");
            if paper_type.contains("申论") || subject.contains("申论") {
                "constructed_response".to_string()
            } else {
                "objective".to_string()
            }
        } else {
            raw
        }
    };
    let stem = section(body, "题干", "题目")
        .map(clean_text)
        .unwrap_or_default();
    let title = first_heading(body).unwrap_or_else(|| {
        let subject = fm.string("subject");
        let region = fm.string("region");
        let year = fm.i64("year");
        let no = fm.opt_i64("question_no").unwrap_or(0);
        format!("{year}年{region}考{subject}第{no}题")
    });
    Some(QuestionRecord {
        question_id: qid,
        paper_id: fm.string("paper_id"),
        region: fm.string("region"),
        year: fm.i64("year"),
        exam_type: fm.string("exam_type"),
        paper_type: fm.string("paper_type"),
        subject: fm.string("subject"),
        question_type: {
            let sub = fm.string("subtype");
            if sub.is_empty() {
                fm.string("question_type")
            } else {
                sub
            }
        },
        difficulty: fm.i64("difficulty"),
        knowledge_point_ids: fm.list("knowledge_points"),
        title,
        stem: stem.chars().take(600).collect(),
        item_model,
        review_status: fm.string("review_status"),
        content_hash: fm.string("content_hash"),
        asset_refs: {
            let mut a = fm.list("asset_refs");
            if a.is_empty() {
                a = fm.list("question_asset_refs");
            }
            a
        },
        material_ids: {
            let mut m = fm.list("material_ids");
            if m.is_empty() {
                if let Some(id) = fm.raw("material_id") {
                    if !id.is_empty() && id != "null" {
                        m.push(id.clone());
                    }
                }
            }
            m
        },
        question_no: fm.opt_i64("question_no"),
        path: path.to_string(),
        source_file: fm.string("source_file"),
        tags: fm.list("tags"),
        // silence unused warning-free access to the manifest version
        ..Default::default()
    })
    .map(|mut q| {
        if q.question_type.is_empty() {
            q.question_type = "客观题".into();
        }
        let _ = meta.content_version.clone();
        q
    })
}

fn parse_paper(path: &str, text: &str) -> Option<PaperRecord> {
    let (fm_text, _body) = split_frontmatter(text);
    let fm = parse_frontmatter(fm_text?);
    let pid = fm.string("paper_id");
    if pid.is_empty() {
        return None;
    }
    let paper_type = fm.string("paper_type");
    let duration = if paper_type.contains("申论") {
        9000
    } else if paper_type.contains("行测") {
        7200
    } else {
        7200
    };
    Some(PaperRecord {
        paper_id: pid,
        title: fm.string("title"),
        // 上游有「全国/国考」这种复合写法（2015–2025 国考卷），而客户端地区筛选
        // 按 region 精确匹配，会让国考卷在下拉里被拆成「全国」「全国/国考」两项。
        // 卷子的 exam_type 已经写明「国考」，这里归一成首段。
        region: fm
            .string("region")
            .split('/')
            .next()
            .unwrap_or("")
            .trim()
            .to_string(),
        year: fm.i64("year"),
        exam_type: fm.string("exam_type"),
        paper_type,
        batch: fm.string("batch"),
        question_ids: fm.list("question_ids"),
        material_ids: fm.list("material_ids"),
        duration_seconds: duration,
        review_status: fm.string("review_status"),
        path: path.to_string(),
    })
}

fn parse_material(path: &str, text: &str) -> Option<MaterialRecord> {
    let (fm_text, body) = split_frontmatter(text);
    let fm = parse_frontmatter(fm_text?);
    let mid = fm.string("material_id");
    if mid.is_empty() {
        return None;
    }
    Some(MaterialRecord {
        material_id: mid,
        paper_id: fm.string("paper_id"),
        region: fm.string("region"),
        year: fm.i64("year"),
        title: first_heading(body).unwrap_or_else(|| fm.string("material_id")),
        question_ids: fm.list("question_ids"),
        asset_refs: fm.list("asset_refs"),
        review_status: fm.string("review_status"),
        path: path.to_string(),
    })
}

fn parse_kp(path: &str, text: &str) -> Option<KpRecord> {
    let (fm_text, body) = split_frontmatter(text);
    let fm = parse_frontmatter(fm_text?);
    let kid = fm.string("knowledge_point_id");
    if kid.is_empty() {
        return None;
    }
    let subject_code = fm.string("subject_code");
    Some(KpRecord {
        knowledge_point_id: kid,
        title: {
            let n = fm.string("name");
            if n.is_empty() {
                first_heading(body).unwrap_or_default()
            } else {
                n
            }
        },
        subject: {
            let seg: Vec<&str> = path.split('/').collect();
            seg.get(2).map(|s| s.to_string()).unwrap_or_default()
        },
        subject_code,
        parent_id: {
            let p = fm.string("parent_id");
            if p.is_empty() || p == "null" {
                None
            } else {
                Some(p)
            }
        },
        path: path.to_string(),
        kp_path: fm.string("path"),
        level: fm.i64("level"),
        body: body.to_string(),
        review_status: fm.string("review_status"),
        tags: fm.list("tags"),
    })
}

fn parse_card(path: &str, text: &str) -> Option<CardRecord> {
    let (fm_text, body) = split_frontmatter(text);
    let fm = parse_frontmatter(fm_text?);
    let cid = fm.string("knowledge_card_id");
    if cid.is_empty() {
        return None;
    }
    let cc = fm.string("content_category_code");
    let subject_code = fm.string("subject_code");
    let segs: Vec<&str> = path.split('/').collect();
    // 07-专题/命题规律/<level1>/<level2>/...
    let level1 = segs.get(2).map(|s| s.to_string()).unwrap_or_default();
    let level2 = segs.get(3).map(|s| s.to_string()).unwrap_or_default();
    // 卡片 frontmatter 自带 ui_subject / ui_level*，应优先采用：
    // 本库 subject_code "SL" 实际表示数量关系，用前缀判断会把行测卡误判成申论。
    let ui_subject = {
        let declared = fm.string("ui_subject");
        if !declared.is_empty() {
            declared
        } else if cc == "SL" || level1.contains("申论") {
            "申论知识".to_string()
        } else {
            "行测知识".to_string()
        }
    };
    // 深度知识点卡片（KC-V4KP-*）自带讲义与导图，前端要求版本 >= 2 才展示；
    // 其余卡片保持题库标注的版本，缺省为 1。
    let guide_version = {
        let v = fm.i64("learning_guide_version").max(1);
        if cid.starts_with("KC-V4KP-") || cid.starts_with("KC-SL-") {
            v.max(2)
        } else {
            v
        }
    };
    Some(CardRecord {
        knowledge_card_id: cid,
        title: {
            let t = fm.string("title");
            if t.is_empty() {
                first_heading(body).unwrap_or_default()
            } else {
                t
            }
        },
        summary: fm.string("summary"),
        content_category_code: cc,
        subject_code,
        card_type: fm.string("card_type"),
        knowledge_point_ids: fm.list("knowledge_point_ids"),
        ui_subject,
        ui_level1: {
            let v = fm.string("ui_level1");
            if v.is_empty() { level1 } else { v }
        },
        ui_level2: {
            let v = fm.string("ui_level2");
            if v.is_empty() { level2 } else { v }
        },
        ui_level3: {
            let v = fm.string("ui_level3");
            if v.is_empty() { fm.string("title") } else { v }
        },
        source_section_aliases: fm.list("source_section_aliases"),
        method_tags: fm.list("method_tags"),
        regional_tags: fm.list("regional_tags"),
        evidence_question_ids: fm.list("evidence_question_ids"),
        support_question_ids: fm.list("support_question_ids"),
        boundary_question_ids: fm.list("boundary_question_ids"),
        counterexample_question_ids: fm.list("counterexample_question_ids"),
        independent_support_count: fm.i64("independent_support_count"),
        observed_region_codes: fm.list("observed_region_codes"),
        observed_years: fm
            .list("observed_years")
            .iter()
            .filter_map(|x| x.parse::<i64>().ok())
            .collect(),
        evidence_grade: fm.string("evidence_grade"),
        claim_authority: fm.string("claim_authority"),
        review_status: fm.string("review_status"),
        distribution_status: fm.string("distribution_status"),
        body: body.to_string(),
        path: path.to_string(),
        learning_guide_version: guide_version,
        knowledge_card_role: fm.string("knowledge_card_role"),
    })
}

// ─── Query helpers used by commands ─────────────────────────────────

pub fn summary_json(q: &QuestionRecord) -> Value {
    json!({
        "itemModel": q.item_model,
        "questionId": q.question_id,
        "title": q.title,
        "region": q.region,
        "year": q.year,
        "subject": q.subject,
        "questionType": q.question_type,
        "difficulty": q.difficulty,
        "paperId": q.paper_id,
        "knowledgePointIds": q.knowledge_point_ids,
    })
}

pub fn paper_json(p: &PaperRecord) -> Value {
    json!({
        "paperId": p.paper_id,
        "title": p.title,
        "region": p.region,
        "year": p.year,
        "examType": p.exam_type,
        "paperType": p.paper_type,
        "batch": p.batch,
        "questionIds": p.question_ids,
        "durationSeconds": p.duration_seconds,
        "reviewStatus": p.review_status,
        "questionCount": p.question_ids.len(),
    })
}

fn parse_options(s: &str) -> Vec<Value> {
    let mut out = Vec::new();
    for line in s.lines() {
        let t = line.trim();
        let t = t.strip_prefix("- ").unwrap_or(t);
        let t = t.strip_prefix("* ").unwrap_or(t);
        let mut chars = t.chars();
        if let (Some(key), Some(sep)) = (chars.next(), chars.next()) {
            if key.is_ascii_uppercase()
                && matches!(sep, '.' | '、' | '．' | ')' | '）' | '。' | ':')
            {
                let text = chars.as_str().trim().to_string();
                if !text.is_empty() {
                    out.push(json!({"key": key.to_string(), "text": text}));
                    continue;
                }
            }
        }
        if !t.is_empty() && out.is_empty() {
            out.push(json!({"key": "", "text": t.to_string()}));
        }
    }
    out
}

fn answer_keys(raw: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for piece in raw {
        for c in piece.chars() {
            if c.is_ascii_uppercase() {
                out.push(c.to_string());
            }
        }
    }
    out
}

fn join_sections(body: &str, names: &[&str]) -> String {
    let mut parts: Vec<String> = Vec::new();
    for n in names {
        if let Some(s) = section(body, n, "") {
            let c = clean_text_keep_images(s);
            if !c.is_empty() {
                parts.push(c);
            }
        }
    }
    parts.join("\n\n")
}

/// Render a full question payload (the shape the frontend consumes).
pub fn question_detail_json(text: &str, rec: &QuestionRecord) -> Value {
    let (fm_text, body) = split_frontmatter(text);
    let fm = parse_frontmatter(fm_text.unwrap_or(""));
    let constructed = rec.item_model == "constructed_response";

    let mut stem = if constructed {
        join_sections(body, &["题目", "题干"])
    } else {
        section(body, "题干", "题目")
            .map(clean_text_keep_images)
            .unwrap_or_default()
    };
    let requirements = if constructed {
        join_sections(body, &["作答要求", "要求"])
    } else {
        String::new()
    };
    if constructed && !requirements.is_empty() {
        if !stem.is_empty() {
            stem.push_str("\n\n");
        }
        stem.push_str(&requirements);
    }

    let options = if constructed {
        Vec::new()
    } else {
        parse_options(&section(body, "选项", "").map(clean_text).unwrap_or_default())
    };

    let correct = if constructed {
        Vec::new()
    } else {
        let mut keys = answer_keys(&fm.list("correct_answer"));
        if keys.is_empty() {
            if let Some(raw) = section(body, "正确答案", "") {
                keys = answer_keys(&[clean_text(raw)]);
            }
        }
        keys
    };

    let explanation = if constructed {
        join_sections(
            body,
            &["参考答案", "评分要点", "解题思路", "解析", "标准解析"],
        )
    } else {
        let mut e = join_sections(body, &["解析", "答案解析"]);
        if e.is_empty() {
            e = section(body, "解析", "")
                .map(clean_text)
                .unwrap_or_default();
        }
        e
    };

    // 行测的资料分析题通常把「材料」直接写在题目文件里（文字 + 表格 + 图例 + 图表），
    // 只在材料文件里留一张转好的图片。这里统一从题目正文抽取材料，
    // 前端拿到非空 material 后就不再依赖外部材料文件。
    let material = {
        let m = join_sections(body, &["引用材料", "材料", "给定资料"]);
        if m.trim().is_empty() {
            Value::Null
        } else if constructed {
            Value::String(m)
        } else {
            let t = clean_text_keep_images(&m);
            if t.trim().is_empty() {
                Value::Null
            } else {
                Value::String(t)
            }
        }
    };

    let constructed_response = if constructed {
        let materials: Vec<Value> = rec
            .material_ids
            .iter()
            .enumerate()
            .map(|(i, id)| json!({"materialId": id, "title": format!("材料{}", i + 1)}))
            .collect();
        let text_or_null = |s: String| {
            let t = s.trim().to_string();
            if t.is_empty() || t.eq_ignore_ascii_case("null") || t.eq_ignore_ascii_case("none") {
                Value::Null
            } else {
                Value::String(t)
            }
        };
        json!({
            "taskType": rec.question_type,
            "responseRole": text_or_null(fm.string("response_role")),
            "responseScope": text_or_null(fm.string("response_scope")),
            "requirements": requirements,
            "wordLimit": Value::Null,
            "wordLimitMin": Value::Null,
            "materials": materials,
            "solution": explanation,
            "structureSuggestion": "",
            "commonMistakes": "",
            // 提交后前端直接渲染「参考答案」块，字段缺失会让整页崩到错误占位，
            // 因此这里必须始终给字符串：优先用解析原文，没有就给出明确占位说明。
            "referenceAnswer": if explanation.is_empty() {
                "本题暂未收录参考答案，请结合材料与来源解析自行复盘。".to_string()
            } else {
                explanation.clone()
            },
            "referenceAnswerStatus": if explanation.is_empty() { "unknown" } else { "verified" },
        })
    } else {
        Value::Null
    };

    json!({
        "itemModel": rec.item_model,
        "questionId": rec.question_id,
        "contentVersion": fm.string("content_version"),
        "contentHash": rec.content_hash,
        "paperId": rec.paper_id,
        "region": rec.region,
        "year": rec.year,
        "subject": rec.subject,
        "questionType": rec.question_type,
        "difficulty": rec.difficulty,
        "title": rec.title,
        "stem": stem,
        "options": options,
        "correctAnswer": correct,
        "explanation": explanation,
        "knowledgePointIds": rec.knowledge_point_ids,
        "assetUrls": rec.asset_refs,
        "reviewStatus": rec.review_status,
        "sourceSummary": rec.source_file,
        "materialIds": rec.material_ids,
        // 前端优先用 materialId（单数）取材料，缺失时会回退到从题干正则猜 ID。
        "materialId": rec.material_ids.first().cloned().unwrap_or_default(),
        "material": material,
        "constructedResponse": constructed_response,
        // 前端作答页会无条件遍历这两个集合，缺字段会让提交后的复盘区整页报错。
        "analyses": Vec::<Value>::new(),
        "reviewEvidence": Vec::<String>::new(),
    })
}

pub fn material_detail_json(text: &str, rec: &MaterialRecord) -> Value {
    let (_, body) = split_frontmatter(text);
    // 资料分析/图形推理的材料常常只有一张渲染图，正文里没有任何文字。
    // 之前统一走 clean_text 会把图片链接也剔掉，得到空正文，
    // 前端据此判定「材料未完整加载」并禁止作答。这里保留图片，
    // 并在正文确实为空时给出占位说明。
    let mut body_text = section(body, "材料正文", "正文")
        .map(clean_text_keep_images)
        .unwrap_or_default();
    if body_text.trim().is_empty() {
        body_text = clean_text_keep_images(body).trim().to_string();
    }
    if body_text.trim().is_empty() {
        body_text = if rec.asset_refs.is_empty() {
            String::new()
        } else {
            "本题材料以图片形式给出，请查看下方图片。".to_string()
        };
    }
    json!({
        "materialId": rec.material_id,
        "paperId": rec.paper_id,
        "region": rec.region,
        "year": rec.year,
        "title": rec.title,
        "questionIds": rec.question_ids,
        "assetUrls": rec.asset_refs,
        "reviewStatus": rec.review_status,
        "body": body_text,
        "sources": section(body, "来源", "").map(clean_text).unwrap_or_default(),
    })
}

pub fn kp_detail_json(rec: &KpRecord, related: Vec<String>) -> Value {
    json!({
        "knowledgePointId": rec.knowledge_point_id,
        "title": rec.title,
        "subject": rec.subject,
        "parentIds": rec.parent_id.clone().map(|p| vec![p]).unwrap_or_default(),
        "body": rec.body,
        "reviewStatus": rec.review_status,
        "relatedQuestionIds": related,
    })
}

pub fn card_detail_json(c: &CardRecord) -> Value {
    let mut v = card_list_json(c);
    if let Value::Object(m) = &mut v {
        m.insert(
            "evidenceQuestionIds".into(),
            json!(c.evidence_question_ids),
        );
        m.insert("supportQuestionIds".into(), json!(c.support_question_ids));
        m.insert(
            "boundaryQuestionIds".into(),
            json!(c.boundary_question_ids),
        );
        m.insert(
            "counterexampleQuestionIds".into(),
            json!(c.counterexample_question_ids),
        );
        m.insert("independentSupportCount".into(), json!(c.independent_support_count));
        m.insert("observedRegionCodes".into(), json!(c.observed_region_codes));
        m.insert("observedYears".into(), json!(c.observed_years));
        m.insert("claimAuthority".into(), json!(c.claim_authority));
        m.insert("body".into(), json!(c.body));
        m.insert("learningGuide".into(), Value::Null);
    }
    v
}

pub fn card_list_json(c: &CardRecord) -> Value {
    json!({
        "knowledgeCardId": c.knowledge_card_id,
        "title": c.title,
        "summary": c.summary,
        "contentCategoryCode": c.content_category_code,
        "subjectCode": c.subject_code,
        "cardType": c.card_type,
        "knowledgePointIds": c.knowledge_point_ids,
        "uiSubject": c.ui_subject,
        "uiLevel1": c.ui_level1,
        "uiLevel2": c.ui_level2,
        "uiLevel3": c.ui_level3,
        "sourceSectionAliases": c.source_section_aliases,
        "methodTags": c.method_tags,
        "regionalTags": c.regional_tags,
        "learningGuideVersion": c.learning_guide_version,
        "evidenceQuestionCount": c.evidence_question_ids.len(),
        "supportCount": c.support_question_ids.len(),
        "counterexampleCount": c.counterexample_question_ids.len(),
        "observedRegionCount": c.observed_region_codes.len(),
        "observedYearCount": c.observed_years.len(),
        "evidenceGrade": c.evidence_grade,
        "reviewStatus": c.review_status,
        "distributionStatus": c.distribution_status,
    })
}

#[cfg(test)]
mod frontmatter_tests {
    use super::parse_frontmatter;

    #[test]
    fn reads_indented_and_flat_lists() {
        let fm = "material_id: M1\n\
                  asset_refs:\n  - 09-附件/省考/安徽/a.png\n  - b.png\n\
                  question_ids:\n  - Q1\n\
                  review_evidence:\n  boundaries: []\n    - nested-a\n";
        let parsed = parse_frontmatter(fm);
        assert_eq!(parsed.list("asset_refs"), vec!["09-附件/省考/安徽/a.png", "b.png"]);
        assert_eq!(parsed.list("question_ids"), vec!["Q1"]);
        assert!(parsed.list("review_evidence").is_empty());
    }
}
