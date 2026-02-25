use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use hashbrown::HashMap as FastMap;
use memmap2::Mmap;
use rayon::prelude::*;
use walkdir::WalkDir;

// ─────────────────────────────────────────────
// Method 1: Naive linear scan (baseline)
// ─────────────────────────────────────────────
fn naive_scan(root: &Path, query: &str) -> (Vec<PathBuf>, Duration) {
    let t = Instant::now();
    let results: Vec<PathBuf> = WalkDir::new(root)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
        .filter(|e| {
            fs::read_to_string(e.path())
                .map(|c| c.contains(query))
                .unwrap_or(false)
        })
        .map(|e| e.path().to_owned())
        .collect();
    (results, t.elapsed())
}

// ─────────────────────────────────────────────
// Method 2: Parallel scan with Rayon
// ─────────────────────────────────────────────
fn parallel_scan(root: &Path, query: &str) -> (Vec<PathBuf>, Duration) {
    let t = Instant::now();
    let files: Vec<PathBuf> = WalkDir::new(root)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
        .map(|e| e.path().to_owned())
        .collect();

    let results: Vec<PathBuf> = files
        .par_iter()
        .filter(|p| {
            fs::read_to_string(p)
                .map(|c| c.contains(query))
                .unwrap_or(false)
        })
        .cloned()
        .collect();

    (results, t.elapsed())
}

// ─────────────────────────────────────────────
// Method 3: mmap-based parallel scan
// ─────────────────────────────────────────────
fn mmap_scan(root: &Path, query: &[u8]) -> (Vec<PathBuf>, Duration) {
    let t = Instant::now();
    let files: Vec<PathBuf> = WalkDir::new(root)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
        .map(|e| e.path().to_owned())
        .collect();

    let results: Vec<PathBuf> = files
        .par_iter()
        .filter(|p| {
            if let Ok(f) = std::fs::File::open(p) {
                if let Ok(mmap) = unsafe { Mmap::map(&f) } {
                    return mmap.windows(query.len()).any(|w| w == query);
                }
            }
            false
        })
        .cloned()
        .collect();

    (results, t.elapsed())
}

// ─────────────────────────────────────────────
// Method 4: In-memory inverted index
// ─────────────────────────────────────────────
struct InvertedIndex {
    index: FastMap<String, Vec<u32>>,
    files: Vec<PathBuf>,
}

impl InvertedIndex {
    fn build(root: &Path) -> (Self, Duration) {
        let t = Instant::now();
        let mut index: FastMap<String, Vec<u32>> = FastMap::new();
        let mut files: Vec<PathBuf> = Vec::new();

        for entry in WalkDir::new(root)
            .into_iter()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_type().is_file())
        {
            let file_id = files.len() as u32;
            let path = entry.path().to_owned();

            if let Ok(content) = fs::read_to_string(&path) {
                for token in content
                    .split(|c: char| !c.is_alphanumeric())
                    .filter(|t| t.len() >= 2)
                    .map(|t| t.to_lowercase())
                {
                    index.entry(token).or_default().push(file_id);
                }
            }
            files.push(path);
        }

        for list in index.values_mut() {
            list.sort_unstable();
            list.dedup();
        }

        (Self { index, files }, t.elapsed())
    }

    fn search(&self, query: &str) -> (Vec<&PathBuf>, Duration) {
        let t = Instant::now();
        let terms: Vec<String> = query.split_whitespace().map(|t| t.to_lowercase()).collect();
        if terms.is_empty() { return (vec![], t.elapsed()); }

        let mut candidates: Option<Vec<u32>> = None;
        for term in &terms {
            let posting = self.index.get(term).map(|v| v.as_slice()).unwrap_or(&[]);
            candidates = Some(match candidates {
                None => posting.to_vec(),
                Some(c) => {
                    let mut result = Vec::new();
                    let (mut i, mut j) = (0, 0);
                    while i < c.len() && j < posting.len() {
                        match c[i].cmp(&posting[j]) {
                            std::cmp::Ordering::Equal => { result.push(c[i]); i += 1; j += 1; }
                            std::cmp::Ordering::Less => i += 1,
                            std::cmp::Ordering::Greater => j += 1,
                        }
                    }
                    result
                }
            });
        }

        let ids = candidates.unwrap_or_default();
        let results: Vec<&PathBuf> = ids.iter().map(|&id| &self.files[id as usize]).collect();
        (results, t.elapsed())
    }

    fn ram_estimate_kb(&self) -> usize {
        let tokens_mem: usize = self.index.keys().map(|k| k.len() + 24).sum();
        let postings_mem: usize = self.index.values().map(|v| v.len() * 4 + 24).sum();
        let files_mem: usize = self.files.iter().map(|p| p.as_os_str().len() + 16).sum();
        (tokens_mem + postings_mem + files_mem) / 1024
    }
}

fn main() {
    let root = Path::new("/home/claude/file_search_benchmark/testdata");
    let queries = vec!["konie", "robot farma", "embedding wektor", "kernel linux"];

    println!("\n╔══════════════════════════════════════════════════════════════╗");
    println!("║        FILE SEARCH BENCHMARK — Rust                          ║");
    println!("╚══════════════════════════════════════════════════════════════╝\n");

    let total_files: usize = WalkDir::new(root)
        .into_iter().filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file()).count();
    println!("📁 Total files: {}", total_files);

    println!("⚙️  Building inverted index...");
    let (idx, build_time) = InvertedIndex::build(root);
    println!("   ✅ Built in {:.2?} | RAM ≈ {} KB\n", build_time, idx.ram_estimate_kb());

    let mut json_rows = String::from("[\n");

    for (qi, query) in queries.iter().enumerate() {
        println!("─────────────────────────────────────────────────────────────");
        println!("🔎 Query: \"{}\"", query);

        let (r1, t1) = naive_scan(root, query);
        println!("  [1] Naive scan:      {:>8.2?}  | hits: {}", t1, r1.len());

        let (r2, t2) = parallel_scan(root, query);
        println!("  [2] Parallel Rayon:  {:>8.2?}  | hits: {}", t2, r2.len());

        let first_term = query.split_whitespace().next().unwrap_or(query);
        let (r3, t3) = mmap_scan(root, first_term.as_bytes());
        println!("  [3] mmap parallel:   {:>8.2?}  | hits: {} (1st term)", t3, r3.len());

        let (r4, t4) = idx.search(query);
        println!("  [4] Inverted index:  {:>8.2?}  | hits: {}", t4, r4.len());

        if t4.as_micros() > 0 {
            println!("  📊 Speedup vs naive: {:.0}×  vs parallel: {:.0}×",
                t1.as_secs_f64() / t4.as_secs_f64(),
                t2.as_secs_f64() / t4.as_secs_f64());
        }

        if qi > 0 { json_rows.push_str(",\n"); }
        json_rows.push_str(&format!(
            r#"  {{"query":"{}","naive_ms":{:.3},"parallel_ms":{:.3},"mmap_ms":{:.3},"index_ms":{:.6},"hits":{}}}"#,
            query,
            t1.as_secs_f64()*1000.0,
            t2.as_secs_f64()*1000.0,
            t3.as_secs_f64()*1000.0,
            t4.as_secs_f64()*1000.0,
            r4.len()
        ));
    }
    json_rows.push_str("\n]");

    println!("\n═══════════════════════════════════════════════════════════════");
    println!("📋 Unique tokens: {} | Files: {} | RAM: {} KB", 
        idx.index.len(), idx.files.len(), idx.ram_estimate_kb());
    println!("   Build time: {:.2?}", build_time);

    let full_json = format!(
        r#"{{"lang":"rust","total_files":{},"index_build_ms":{:.3},"index_ram_kb":{},"results":{}}}"#,
        total_files, build_time.as_secs_f64()*1000.0, idx.ram_estimate_kb(), json_rows
    );
    fs::write("/home/claude/file_search_benchmark/rust_results.json", full_json).unwrap();
    println!("✅ Results saved to rust_results.json");
}
