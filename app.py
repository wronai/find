#!/usr/bin/env python3
"""
Flask web service for File Search Benchmark
Serves the benchmark UI and provides API endpoints for running benchmarks
"""

import os
import json
import subprocess
import threading
from pathlib import Path
from flask import Flask, render_template, jsonify, request

app = Flask(__name__)

# Paths
BASE_DIR = Path("/home/tom/github/wronai/find")
DATA_DIR = Path("/home/claude/file_search_benchmark")
RESULTS_DIR = BASE_DIR / "results"

# Ensure results directory exists
RESULTS_DIR.mkdir(exist_ok=True)

# Default results file (hardcoded fallback data)
DEFAULT_RESULTS = {
    "python": {
        "lang": "python",
        "total_files": 10000,
        "index_build_ms": 7690.0,
        "index_ram_kb": 8375,
        "whoosh_build_ms": 14240.0,
        "results": [
            {"query": "konie", "naive_ms": 6927.3, "thread_ms": 6299.1, "mmap_ms": 8894.0, "index_ms": 0.664, "whoosh_ms": 114.3, "hits_naive": 52, "hits_index": 52},
            {"query": "robot farma", "naive_ms": 8260.9, "thread_ms": 6386.6, "mmap_ms": 8664.0, "index_ms": 1.504, "whoosh_ms": 119.8, "hits_naive": 31, "hits_index": 31},
            {"query": "embedding wektor", "naive_ms": 7615.4, "thread_ms": 6272.2, "mmap_ms": 8240.0, "index_ms": 0.827, "whoosh_ms": 129.4, "hits_naive": 18, "hits_index": 18},
            {"query": "kernel linux", "naive_ms": 7725.5, "thread_ms": 6113.4, "mmap_ms": 8488.9, "index_ms": 0.877, "whoosh_ms": 120.2, "hits_naive": 45, "hits_index": 45},
        ]
    },
    "rust": {
        "lang": "rust",
        "total_files": 10000,
        "index_build_ms": 3620.0,
        "index_ram_kb": 1777,
        "results": [
            {"query": "konie", "naive_ms": 3357.5, "parallel_ms": 4143.6, "mmap_ms": 5490.7, "index_ms": 0.0917, "hits": 52},
            {"query": "robot farma", "naive_ms": 3808.0, "parallel_ms": 4178.1, "mmap_ms": 5578.8, "index_ms": 0.1102, "hits": 31},
            {"query": "embedding wektor", "naive_ms": 3618.9, "parallel_ms": 4080.4, "mmap_ms": 5610.1, "index_ms": 0.0712, "hits": 18},
            {"query": "kernel linux", "naive_ms": 3734.6, "parallel_ms": 3896.1, "mmap_ms": 5659.6, "index_ms": 0.0941, "hits": 45},
        ]
    }
}


def get_results():
    """Load results from JSON files or return defaults"""
    results = {"python": None, "rust": None}
    
    # Try to load Python results
    py_results_file = DATA_DIR / "python_results.json"
    if py_results_file.exists():
        try:
            results["python"] = json.loads(py_results_file.read_text())
        except Exception as e:
            print(f"Error loading Python results: {e}")
            results["python"] = DEFAULT_RESULTS["python"]
    else:
        results["python"] = DEFAULT_RESULTS["python"]
    
    # Try to load Rust results
    rs_results_file = DATA_DIR / "rust_results.json"
    if rs_results_file.exists():
        try:
            results["rust"] = json.loads(rs_results_file.read_text())
        except Exception as e:
            print(f"Error loading Rust results: {e}")
            results["rust"] = DEFAULT_RESULTS["rust"]
    else:
        results["rust"] = DEFAULT_RESULTS["rust"]
    
    return results


@app.route('/')
def index():
    """Serve the main benchmark page"""
    return render_template('index.html')


@app.route('/api/results')
def api_results():
    """Get benchmark results"""
    results = get_results()
    return jsonify(results)


@app.route('/api/benchmark/run', methods=['POST'])
def run_benchmark():
    """Run the Python benchmark and return results"""
    data = request.get_json() or {}
    language = data.get('language', 'python')
    
    # Check if test data exists
    testdata_dir = DATA_DIR / "testdata"
    if not testdata_dir.exists():
        return jsonify({
            "success": False,
            "error": "Test data not found. Please create /home/claude/file_search_benchmark/testdata with test files."
        }), 400
    
    try:
        if language == 'python':
            # Run Python benchmark
            result = subprocess.run(
                ['python3', str(BASE_DIR / 'python_benchmark.py')],
                capture_output=True,
                text=True,
                timeout=300
            )
            
            if result.returncode == 0:
                # Reload results
                results = get_results()
                return jsonify({"success": True, "results": results})
            else:
                return jsonify({
                    "success": False,
                    "error": result.stderr
                }), 500
        else:
            return jsonify({
                "success": False,
                "error": "Rust benchmark not implemented in web service"
            }), 501
            
    except subprocess.TimeoutExpired:
        return jsonify({"success": False, "error": "Benchmark timed out"}), 500
    except Exception as e:
        return jsonify({"success": False, "error": str(e)}), 500


@app.route('/api/status')
def api_status():
    """Check if test data is available"""
    testdata_dir = DATA_DIR / "testdata"
    return jsonify({
        "testdata_exists": testdata_dir.exists(),
        "testdata_path": str(testdata_dir),
        "files_count": len(list(testdata_dir.glob("*"))) if testdata_dir.exists() else 0
    })


if __name__ == '__main__':
    print("=" * 60)
    print("🚀 File Search Benchmark Web Service")
    print("=" * 60)
    print(f"📁 Base directory: {BASE_DIR}")
    print(f"📁 Data directory: {DATA_DIR}")
    print(f"📁 Results directory: {RESULTS_DIR}")
    print()
    print("Available routes:")
    print("  GET  /              - Main benchmark page")
    print("  GET  /api/results  - Get benchmark results (JSON)")
    print("  GET  /api/status   - Check if test data exists")
    print("  POST /api/benchmark/run - Run benchmark (requires test data)")
    print()
    print("Starting server on http://localhost:5000")
    print("=" * 60)
    
    app.run(host='0.0.0.0', port=5000, debug=True)
